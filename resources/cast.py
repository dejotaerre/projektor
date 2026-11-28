import fcntl
import ipaddress
import json
import mimetypes
import os
from pathlib import Path
import queue
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from uuid import UUID

def cache_directory():
    directory = Path(os.environ.get('XDG_CACHE_HOME', str(Path.home()/'.cache'))) / 'projektor/cast'
    directory.mkdir(parents=True, exist_ok=True)
    return directory

def remove_stale_sessions(directory):
    # El bloqueo de cada sesión evita borrar una transmisión activa.
    for path in directory.glob('session-*'):
        if path.is_symlink() or not path.is_dir():
            continue
        try:
            opened = (path/'.active').open('a')
        except FileNotFoundError:
            continue
        with opened as lease:
            try:
                fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                continue
            shutil.rmtree(path)

def cleanup_sessions():
    directory = cache_directory()
    with (directory/'.cleanup.lock').open('a') as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        remove_stale_sessions(directory)

def create_session():
    directory = cache_directory()
    with (directory/'.cleanup.lock').open('a') as guard:
        fcntl.flock(guard, fcntl.LOCK_EX)
        remove_stale_sessions(directory)
        path = Path(tempfile.mkdtemp(prefix='session-', dir=directory))
        lease = (path/'.active').open('a')
        fcntl.flock(lease, fcntl.LOCK_EX)
        return path, lease

def emit(**value):
    print(json.dumps(value, ensure_ascii=False), flush=True)

def probe(path):
    result = subprocess.run(['ffprobe','-v','error','-show_streams','-show_format','-of','json',path],
                            capture_output=True, timeout=25, check=True)
    data = json.loads(result.stdout)
    tracks = []
    for stream in data.get('streams',[]):
        kind = stream.get('codec_type')
        codec = stream.get('codec_name','')
        if kind == 'audio' or (kind == 'subtitle' and codec in ('subrip','ass','ssa','webvtt','mov_text','text')):
            tags = stream.get('tags', {})
            tracks.append({'index':stream['index'], 'kind':kind,
                           'label': ' · '.join(str(v) for v in (tags.get('language','Sin idioma'), tags.get('title',''),codec) if v)})
    video = Path(path)
    next_index = max((s['index'] for s in data.get('streams', [])), default=-1) + 1
    # Solo se incluyen subtítulos del mismo video, nunca los de otros títulos de la carpeta.
    for candidate in sorted(video.parent.iterdir()):
        if candidate.suffix.lower() not in ('.srt', '.ass', '.ssa', '.vtt') or not candidate.is_file():
            continue
        stem, title = candidate.stem.casefold(), video.stem.casefold()
        if stem != title and not stem.startswith(title + '.'):
            continue
        tracks.append({'index': next_index, 'kind': 'subtitle', 'external': str(candidate),
                       'label': (candidate.name[len(video.stem):].lstrip('.') or candidate.name) + ' · Externo'})
        next_index += 1
    return data, tracks

def export_subtitle(path, tracks, index, target):
    track = next((t for t in tracks if t['index'] == index and t['kind'] == 'subtitle'), None)
    if track is None:
        raise ValueError('Subtítulo no compatible.')
    source = track.get('external', path)
    mapping = '0:s:0' if 'external' in track else f'0:{index}'
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-y', '-i', source,
                    '-map', mapping, '-c:s', 'webvtt', str(target)],
                   capture_output=True, timeout=60, check=True)
    target.write_text(positioned_vtt(target.read_text(), subtitle_preferences(path).get('subtitle_position', 100)), encoding='utf-8')

class MediaServer(ThreadingHTTPServer):
    daemon_threads = True
    def __init__(self, address, remote):
        super().__init__((address,8765), Handler)
        self.remote = remote
        self.token = secrets.token_urlsafe(24)
        self.files = {}
        self.lock = threading.Lock()
    def url(self, name, path):
        with self.lock: self.files[name] = Path(path)
        return 'http://%s:%d/%s/%s' % (self.server_address[0],self.server_address[1],self.token,name)

class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_OPTIONS(self):
        self.send_response(204);self.send_header('Access-Control-Allow-Origin','*')
        self.send_header('Access-Control-Allow-Headers','Range')
        self.send_header('Access-Control-Allow-Methods','GET, HEAD, OPTIONS');self.end_headers()
    def do_HEAD(self): self.serve(False)
    def do_GET(self): self.serve(True)
    def serve(self, body):
        if self.client_address[0] not in (self.server.remote,self.server.server_address[0],'127.0.0.1'):
            self.send_error(403);return
        prefix = '/'+self.server.token+'/'
        if not self.path.startswith(prefix): self.send_error(404);return
        name = self.path[len(prefix):].split('?',1)[0]
        with self.server.lock: path = self.server.files.get(name)
        # Los segmentos solo se sirven desde el directorio temporal de la sesión.
        if path is None and name.startswith('hls/') and hasattr(self.server,'hls'):
            tail=name[4:]
            if '/' not in tail and tail.endswith(('.ts','.m3u8')):
                path=self.server.hls/tail
        if path is None or not path.is_file():self.send_error(404);return
        try:
            with path.open('rb') as f:
                size=os.fstat(f.fileno()).st_size
                start,end=0,size-1
                requested=self.headers.get('Range')
                if requested:
                    import re
                    match=re.fullmatch(r'bytes=(\d*)-(\d*)',requested.strip())
                    if not match or not any(match.groups()):self.send_error(416);return
                    if match[1]:
                        start=int(match[1]);end=min(int(match[2]),size-1) if match[2] else size-1
                    else:start=max(0,size-int(match[2]))
                    if start>end or start>=size:
                        self.send_response(416);self.send_header('Content-Range',f'bytes */{size}');self.end_headers();return
                mime={'.m3u8':'application/vnd.apple.mpegurl','.ts':'video/mp2t','.vtt':'text/vtt'}.get(path.suffix,mimetypes.guess_type(str(path))[0] or 'application/octet-stream')
                self.send_response(206 if requested else 200)
                self.send_header('Content-Type',mime)
                self.send_header('Content-Length',str(max(0,end-start+1)))
                self.send_header('Accept-Ranges','bytes');self.send_header('Access-Control-Allow-Origin','*')
                self.send_header('Access-Control-Expose-Headers','Content-Length, Content-Range')
                self.send_header('Cache-Control','no-store' if path.suffix=='.m3u8' else 'private')
                if requested:self.send_header('Content-Range',f'bytes {start}-{end}/{size}')
                self.end_headers()
                if body:
                    f.seek(start);remaining=end-start+1
                    while remaining>0:
                        block=f.read(min(262144,remaining))
                        if not block:break
                        self.wfile.write(block);remaining-=len(block)
        except (BrokenPipeError,ConnectionResetError,OSError):pass


def shifted_vtt(text, offset):
    import re
    def seconds(value):
        result=0.0
        for part in value.split(':'):result=result*60+float(part)
        return result
    def stamp(value):
        ms=round(max(0,value)*1000)
        return f'{ms//3600000:02}:{ms//60000%60:02}:{ms//1000%60:02}.{ms%1000:03}'
    output=['WEBVTT']
    for block in text.replace('\r','').split('\n\n'):
        lines=block.splitlines()
        for i,line in enumerate(lines):
            match=re.fullmatch(r'((?:\d+:)?\d{2}:\d{2}\.\d{3}) --> ((?:\d+:)?\d{2}:\d{2}\.\d{3})(.*)',line)
            if match:
                start,end=seconds(match[1]),seconds(match[2])
                if end>offset:
                    lines[i]=stamp(start-offset)+' --> '+stamp(end-offset)+match[3]
                    output.append('\n'.join(lines))
                break
    return '\n\n'.join(output)+'\n'

def connect(host):
    import pychromecast
    ip=ipaddress.ip_address(host)
    if ip.version!=4 or not ip.is_private or ip.is_loopback:raise ValueError('Indicá la IP local IPv4 del Chromecast.')
    with urllib.request.urlopen('http://'+host+':8008/setup/eureka_info?options=detail',timeout=5) as response:
        info=json.load(response)
    name=info.get('name') or 'Chromecast'
    cast=pychromecast.get_chromecast_from_host((host,8009,UUID(info['ssdp_udn'].replace('uuid:','')),info.get('model_name') or 'Chromecast',name),tries=2,timeout=5,retry_wait=1)
    cast.wait(timeout=12)
    return cast,name

def subtitle_preferences(path, settings=None):
    if settings is None:
        config = Path(os.environ.get('XDG_CONFIG_HOME', str(Path.home()/'.config'))) / 'projektor/settings.json'
        try: settings = json.loads(config.read_text())
        except FileNotFoundError: settings = {}
    return {**settings, **settings.get('titles', {}).get(path, {})}

def subtitle_style(path, settings=None):
    values = subtitle_preferences(path, settings)
    font = str(values.get('subtitle_font', 'sans-serif'))
    generic = 'MONOSPACED_SANS_SERIF' if any(v in font.lower() for v in ('mono', 'courier')) else ('SERIF' if 'serif' in font.lower() and 'sans' not in font.lower() else 'SANS_SERIF')
    # Cast admite un solo tipo de borde, sin grosor ni sombra simultánea.
    edge = 'OUTLINE' if float(values.get('subtitle_border', 1.65)) > 0 else ('DROP_SHADOW' if float(values.get('subtitle_shadow', 0)) > 0 else 'NONE')
    color = int(values.get('subtitle_color', 0))
    return {
        'foregroundColor': ['#FFFFFFFF', '#FFFF00FF', '#FFE8C0FF'][color if 0 <= color < 3 else 0],
        'backgroundColor': '#00000000', 'windowType': 'NONE',
        'edgeType': edge, 'edgeColor': '#000000FF',
        'fontFamily': font, 'fontGenericFamily': generic,
        'fontScale': max(0.5, min(2.5, float(values.get('subtitle_scale', 1)))),
        'fontStyle': 'NORMAL',
    }

def positioned_vtt(text, position):
    import re
    # Reserva un margen inferior y ancla el bloque por su borde inferior.
    line = max(0.0, min(95.0, float(position) - 5.0))
    pattern = r'^(\d{2,}:\d{2}(?::\d{2})?\.\d{3}\s+-->\s+\d{2,}:\d{2}(?::\d{2})?\.\d{3})([^\r\n]*)$'
    def replace(match):
        options = [v for v in match[2].split() if not v.startswith(('line:', 'vertical:', 'region:'))]
        return match[1] + ' ' + ' '.join(options + [f'line:{line:g}%,end'])
    return re.sub(pattern, replace, text.replace('\r\n','\n'), flags=re.MULTILINE)

def subtitle_media_info(url, path, duration):
    info = {'duration': duration}
    if url:
        info.update(textTrackStyle=subtitle_style(path), tracks=[{
            'trackId': 1, 'trackContentId': url, 'language': 'es',
            'subtype': 'SUBTITLES', 'type': 'TEXT', 'trackContentType': 'text/vtt',
            'name': 'Projektor',
        }])
    return info

def title_profile_filters(path, store=None):
    if store is None:
        config = Path(os.environ.get('XDG_CONFIG_HOME', str(Path.home()/'.config'))) / 'projektor/av-profiles.json'
        try:
            store = json.loads(config.read_text())
        except FileNotFoundError:
            store = {}
    choices = store.get('titles', {}).get(path, {})
    video_filters, audio_filters = [], []
    scale = 'bicubic'
    active = []
    for kind in ('video', 'audio'):
        name = choices.get(kind)
        if not name:
            continue
        profile = next((p for p in store.get('profiles', []) if p['kind'] == kind and p['name'] == name), None)
        if profile is None:
            raise ValueError('Perfil guardado no disponible: ' + name)
        active.append(name)
        for key, value in profile['options'].items():
            if kind == 'video' and key in ('brightness', 'contrast', 'saturation', 'gamma', 'hue'):
                number = float(value)
                if not -100 <= number <= 100:
                    raise ValueError('Valor de perfil no válido: ' + key)
                if key == 'hue':
                    video_filters.append('hue=h=' + str(number * 1.8))
                else:
                    number = number / 100 if key == 'brightness' else (2 ** (number / 100) if key == 'gamma' else 1 + number / 100)
                    video_filters.append('eq=' + key + '=' + str(number))
            elif kind == 'video' and key == 'deband' and value in ('yes', 'no'):
                if value == 'yes': video_filters.append('deband')
            elif kind == 'video' and key == 'deinterlace' and value in ('yes', 'no'):
                if value == 'yes': video_filters.append('yadif')
            elif kind == 'video' and key == 'scale' and value in ('bilinear', 'bicubic', 'lanczos'):
                scale = value
            elif kind == 'audio' and key == 'af':
                # Solo cadenas lavfi: no se ejecutan comandos ni scripts de mpv.
                if value.startswith('lavfi=[') and value.endswith(']'):
                    audio_filters.append(value[7:-1])
                elif value == '': pass
                else: raise ValueError('Filtro de audio no compatible con Chromecast: ' + name)
            elif kind == 'audio' and ((key == 'replaygain' and value == 'no') or (key == 'replaygain-preamp' and float(value) == 0) or (key == 'audio-channels' and value == 'stereo')):
                pass
            else:
                raise ValueError('Ajuste del perfil no compatible con Chromecast: ' + name + ' · ' + key)
    video_filters += ["scale=w='min(1280,iw)':h='min(720,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=" + scale, 'setsar=1']
    return ','.join(video_filters), ','.join(audio_filters), active

def serve(request):
    import logging
    logging.basicConfig(level=logging.ERROR)
    path=str(Path(request['path']).absolute())
    if not Path(path).is_file():raise ValueError('El archivo no está disponible.')
    vf, af, active_profiles = title_profile_filters(path)
    host=request['host'].strip()
    emit(event='message',message='Conectando con el Chromecast…')
    cast,name=connect(host)
    source=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
    source.connect((host,8009));address=source.getsockname()[0];source.close()
    try:server=MediaServer(address,host)
    except OSError:
        cast.disconnect(timeout=5)
        raise ValueError('El puerto 8765 está ocupado. Detené la otra transmisión e intentá nuevamente.') from None
    threading.Thread(target=server.serve_forever,daemon=True).start()
    temp,lease=create_session()
    server.hls=temp
    encoder=None;encoder_log=None;offset=0.0;generation=0;last_position=0.0;seen_playing=False;active_url=""
    controls=queue.Queue()
    cancelled=threading.Event()
    def commands():
        try:
            for line in sys.stdin:
                command=json.loads(line)
                if command.get('command')=='stop':cancelled.set()
                controls.put(command)
        finally:
            cancelled.set();controls.put({'command':'stop'})
    threading.Thread(target=commands,daemon=True).start()
    def terminate(signum, frame):
        cancelled.set()
        controls.put({'command':'stop'})
    previous_handlers = {sig: signal.signal(sig, terminate) for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)}
    try:
        data,tracks=probe(path)
        duration=float(data.get('format',{}).get('duration') or 0)
        video=next((s for s in data['streams'] if s.get('codec_type')=='video'),None)
        if not video:raise ValueError('No se encontró una pista de video.')
        audios=[s for s in data['streams'] if s.get('codec_type')=='audio']
        audio=int(request.get('audio',audios[0]['index'] if audios else -1))
        selected=next((s for s in audios if s['index']==audio),None)
        direct=(Path(path).suffix.lower() in ('.mp4','.m4v') and video.get('codec_name')=='h264'
                and video.get('pix_fmt')=='yuv420p' and video.get('width',0)<=1920 and video.get('height',0)<=1080
                and video.get('level',99)<=41
                and (not audios or (selected==audios[0] and selected.get('codec_name') in ('aac','mp3') and selected.get('channels',9)<=2)))
        if active_profiles:
            direct = False
            emit(event='message', message='Perfiles: ' + ' · '.join(active_profiles))
        subtitle=int(request.get('subtitle',-1));subtitle_url=None
        if subtitle>=0:
            export_subtitle(path, tracks, subtitle, temp/'subtitles.vtt')
            subtitle_url=server.url('subtitles.vtt',temp/'subtitles.vtt')
        mc=cast.media_controller
        def stop_encoder():
            nonlocal encoder,encoder_log
            if encoder is not None:
                if encoder.poll() is None:
                    encoder.send_signal(signal.SIGCONT);encoder.terminate()
                    try:encoder.wait(timeout=4)
                    except subprocess.TimeoutExpired:encoder.kill();encoder.wait()
                encoder=None
            if encoder_log is not None:encoder_log.close();encoder_log=None
        def load(position):
            nonlocal encoder,encoder_log,offset,generation,seen_playing,active_url
            if cancelled.is_set():raise InterruptedError()
            stop_encoder();generation+=1;seen_playing=False
            position=max(0,min(position,max(0,duration-1)))
            if direct:
                offset=0.0
                url=server.url('video.mp4',path)
                mime='video/mp4'
            else:
                offset=position
                emit(event='message',message='Preparando transmisión compatible H.264 / AAC (720p)…')
                if shutil.disk_usage(temp).free<512*1024*1024:raise ValueError('No hay espacio temporal suficiente para transmitir.')
                # Cada salto crea una nueva lista; los originales nunca se modifican.
                for old in temp.glob('stream*'):old.unlink(missing_ok=True)
                stem='stream'+str(generation)
                playlist=temp/(stem+'.m3u8')
                command=['ffmpeg','-hide_banner','-loglevel','error','-nostdin','-y','-re','-ss',str(offset),'-i',path,'-map','0:v:0']
                if selected:command+=['-map',f'0:{audio}']
                if selected and af: command += ['-af', af]
                command+=['-sn','-vf',vf,
                          '-r','30','-c:v','libx264','-preset','veryfast','-profile:v','main','-level:v','3.1','-pix_fmt','yuv420p','-b:v','2500k','-maxrate','3000k','-bufsize','6000k','-g','60','-keyint_min','60','-sc_threshold','0',
                          '-c:a','aac','-ac','2','-ar','48000','-b:a','160k',
                          '-f','hls','-hls_time','2','-hls_playlist_type','event','-hls_flags','independent_segments+temp_file',
                          '-hls_segment_filename',str(temp/(stem+'_%06d.ts')),str(playlist)]
                encoder_log=open(temp/'encoder.log','wb')
                encoder=subprocess.Popen(command,stdout=subprocess.DEVNULL,stderr=encoder_log)
                deadline=time.monotonic()+35
                while time.monotonic()<deadline:
                    if not controls.empty():
                        command=controls.get()
                        if command.get('command')=='stop':raise InterruptedError()
                    if playlist.exists() and playlist.read_text().count('#EXTINF')>=2:break
                    if encoder.poll() is not None:
                        if encoder.returncode!=0:raise ValueError('No se pudo convertir el video para el TV.')
                        if playlist.exists():break
                    time.sleep(.2)
                else:raise ValueError('La preparación del video tardó demasiado.')
                url=server.url('hls/'+playlist.name,playlist)
                mime='application/vnd.apple.mpegurl'
            active_subtitles=subtitle_url
            if subtitle>=0 and not direct and offset>0:
                shifted=temp/('subtitles-'+str(generation)+'.vtt')
                shifted.write_text(shifted_vtt((temp/'subtitles.vtt').read_text(),offset))
                active_subtitles=server.url(shifted.name,shifted)
            if cancelled.is_set():raise InterruptedError()
            active_url=url
            mc.play_media(url,mime,title=request.get('title',Path(path).stem),stream_type='BUFFERED',
                          current_time=position if direct else 0,
                          media_info=subtitle_media_info(active_subtitles, path, duration if direct else max(0,duration-offset)))
            mc.block_until_active(timeout=20)
            if active_subtitles: mc.enable_subtitle(1)
            emit(event='message',message=f'Transmitiendo a {name} · '+('Reproducción directa' if direct else 'Conversión 720p'))
        try:
            load(float(request.get('start',0)))
            last_report=0;last_request=0;started=time.monotonic()
            while True:
                try:cmd=controls.get(timeout=.2)
                except queue.Empty:cmd={}
                action=cmd.get('command')
                if action=='stop':break
                if action=='pause':
                    mc.pause()
                    if encoder and encoder.poll() is None:encoder.send_signal(signal.SIGSTOP)
                elif action=='play':
                    if encoder and encoder.poll() is None:encoder.send_signal(signal.SIGCONT)
                    mc.play()
                elif action=='seek':
                    position=max(0,min(float(cmd['position']),max(0,duration-1)))
                    if direct:mc.seek(position)
                    else:load(position);started=time.monotonic()
                elif action=='volume':cast.set_volume(max(0,min(float(cmd['value']),1)))
                if time.monotonic()-last_request>=2:
                    mc.update_status();last_request=time.monotonic()
                status=mc.status
                own = "http://%s:%d/%s/" % (*server.server_address,server.token)
                if seen_playing and status.content_id and not status.content_id.startswith(own):break
                if seen_playing and status.player_state=='IDLE' and status.idle_reason in ('CANCELLED','INTERRUPTED'):break
                if status.content_id != active_url:
                    if time.monotonic()-started>50:raise ValueError('El TV no pudo cargar la transmisión de la PC.')
                    continue
                if status.player_state=='PLAYING':seen_playing=True
                if status.player_state in ('PLAYING','PAUSED'):
                    last_position=min(duration,offset+float(status.current_time or 0))
                if status.player_state=='IDLE' and status.idle_reason=='ERROR':raise ValueError('El Chromecast rechazó el video o no pudo acceder a la transmisión de la PC.')
                finished=seen_playing and status.player_state=='IDLE' and status.idle_reason=='FINISHED'
                if time.monotonic()-last_report>=1 or finished:
                    emit(event='status',state=status.player_state,position=duration if finished else last_position,
                         duration=duration,finished=finished,valid=seen_playing,volume=cast.status.volume_level)
                    last_report=time.monotonic()
                if finished:break
                if not seen_playing and time.monotonic()-started>50:raise ValueError('El TV no empezó a reproducir. Comprobá la red y el firewall de la PC.')
                if encoder and encoder.poll() not in (None,0):raise ValueError('La conversión del video se interrumpió.')
                if shutil.disk_usage(temp).free<256*1024*1024:raise ValueError('Se detuvo la transmisión por falta de espacio temporal.')
        finally:
            stop_encoder()
            try:
                if (mc.status.content_id or "").startswith("http://%s:%d/%s/" % (*server.server_address,server.token)):mc.stop()
            except Exception:pass
    finally:
        try:
            cast.disconnect(timeout=5)
        finally:
            try:
                server.shutdown();server.server_close()
            finally:
                try:
                    shutil.rmtree(temp)
                finally:
                    lease.close()
                    for sig, handler in previous_handlers.items(): signal.signal(sig, handler)
        emit(event='ended')

def discover():
    from pychromecast.discovery import discover_chromecasts
    devices, browser = discover_chromecasts(timeout=5)
    try:
        result = [{'name': d.friendly_name, 'host': d.host} for d in devices if d.host]
    finally:
        browser.stop_discovery()
    print(json.dumps({'devices':result},ensure_ascii=False))

def main():
    if len(sys.argv)>1 and sys.argv[1]=='cleanup':
        cleanup_sessions()
    elif len(sys.argv)>1 and sys.argv[1]=='discover':
        discover()
    elif len(sys.argv)>1 and sys.argv[1]=='probe':
        data,tracks=probe(sys.argv[2])
        print(json.dumps({'tracks':tracks,'duration':float(data.get('format',{}).get('duration') or 0)}))
    else:
        request=json.loads(sys.stdin.readline())
        serve(request)
if __name__=='__main__':
    try:main()
    except InterruptedError:pass
    except Exception as e:
        emit(event='error',message=str(e) if isinstance(e,ValueError) else 'No se pudo completar la transmisión: '+type(e).__name__)
        sys.exit(1)
