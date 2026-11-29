# Detección periódica para recursos NAS: los eventos locales no siempre llegan desde Samba.
import fcntl
import subprocess
import unicodedata
import struct

def subtitle_config():
    path = Path(os.environ.get('XDG_CONFIG_HOME',str(Path.home()/'.config')))/'projektor/opensubtitles.json'
    try: return json.loads(path.read_text())
    except FileNotFoundError: return {}

def subtitle_session_path():
    return Path(os.environ.get('XDG_CONFIG_HOME',str(Path.home()/'.config')))/'projektor/opensubtitles-session.json'

def subtitle_session():
    try: return json.loads(subtitle_session_path().read_text())
    except (FileNotFoundError, ValueError): return {}

def save_subtitle_session(value):
    path=subtitle_session_path();path.parent.mkdir(parents=True,exist_ok=True)
    fd,temp=tempfile.mkstemp(dir=path.parent,prefix='.os-session-')
    try:
        os.fchmod(fd,0o600)
        with os.fdopen(fd,'w') as output:json.dump(value,output)
        os.replace(temp,path)
    finally:
        if os.path.exists(temp):os.unlink(temp)

def subtitle_api(endpoint, params=None, body=None, anonymous=False, method=None):
    key = subtitle_config().get('key','')
    if not key: raise ValueError('Falta configurar la clave de OpenSubtitles.')
    session = {} if anonymous else subtitle_session()
    host = session.get('base_url','api.opensubtitles.com')
    if host not in ('api.opensubtitles.com','vip-api.opensubtitles.com'):
        raise ValueError('Servidor de OpenSubtitles no válido. Volvé a iniciar sesión.')
    url = 'https://'+host+'/api/v1/'+endpoint
    if params: url += '?'+urllib.parse.urlencode(sorted(params.items()))
    headers = {'Api-Key':key,'User-Agent':'Projektor v0.1','Accept':'application/json'}
    if session.get('token'): headers['Authorization']='Bearer '+session['token']
    data = None
    if body is not None: data=json.dumps(body).encode();headers['Content-Type']='application/json'
    try:
        with urllib.request.urlopen(urllib.request.Request(url,data=data,headers=headers,method=method),timeout=20) as response:
            return json.loads(response.read(4_000_000))
    except urllib.error.HTTPError as error:
        try: details=json.loads(error.read(16384))
        except (ValueError,OSError): details={}
        if not isinstance(details,dict): details={}
        message=str(details.get('message','')).lower()
        if error.code==406 or details.get('remaining')==0 or any(word in message for word in ('quota','download limit','download count','download quota','downloads exceeded','allowed downloads','downloaded your allowed')):
            explanation='Se agotó el cupo de descargas de OpenSubtitles. Esperá a que se renueve o revisá tu cuenta.'
        elif error.code==401:
            explanation=('Usuario o contraseña incorrectos.' if endpoint=='login' else
                'La sesión de OpenSubtitles venció. Volvé a iniciar sesión.' if session.get('token') else 'Clave de OpenSubtitles no válida.')
        elif error.code==403:
            explanation='OpenSubtitles denegó el acceso. Revisá el estado de tu cuenta y los permisos de la clave API.'
        elif error.code==429: explanation='Demasiadas solicitudes a OpenSubtitles. Esperá antes de volver a intentar.'
        elif error.code>=500: explanation='OpenSubtitles tiene un problema temporal. Intentá más tarde.'
        else: explanation='OpenSubtitles no pudo completar la solicitud.'
        # No mostrar respuestas crudas que puedan incluir credenciales o enlaces privados.
        raise ValueError(explanation+' (HTTP '+str(error.code)+')') from None
    except (OSError,ValueError): raise ValueError('No se pudo conectar con OpenSubtitles.') from None

def subtitle_file(link):
    url=urllib.parse.urlparse(link)
    if url.scheme!='https' or not (url.hostname=='opensubtitles.com' or (url.hostname or '').endswith('.opensubtitles.com')):
        raise ValueError('Enlace de subtítulos inválido')
    # El servidor de archivos bloquea el agente predeterminado de urllib (error 1010).
    request=urllib.request.Request(link,headers={'User-Agent':'Projektor v0.1','Accept':'*/*'})
    try:
        with urllib.request.urlopen(request,timeout=30) as response:return response.read(5_000_001)
    except urllib.error.HTTPError as error:
        if error.code==403:
            raise ValueError('El servidor bloqueó el archivo de subtítulos (HTTP 403). La solicitud de descarga pudo consumir cupo; no se reintentó automáticamente.') from None
        raise ValueError('No se pudo obtener el archivo de subtítulos. HTTP '+str(error.code)) from None
    except OSError:
        raise ValueError('Se interrumpió la descarga del archivo de subtítulos. Revisá la conexión.') from None

def subtitle_account_status(refresh=False):
    session=subtitle_session()
    result={'authenticated':bool(session.get('token')), 'username':session.get('username','')}
    if session.get('token'):
        if refresh:
            info=subtitle_api('infos/user').get('data',{})
            result.update({k:info[k] for k in ('remaining_downloads','allowed_downloads','downloads_count','level','vip') if k in info})
        else:
            result.update({k:session.get('user',{}).get(k) for k in ('allowed_downloads','level','vip')})
    return result

def subtitle_command(mode):
    if mode in ('subtitles-list','subtitles-search','subtitles-download'):
        db=connect()
        try: return manual_subtitles(mode,sys.argv[2:],db)
        finally: db.close()
    if mode=='subtitles-config': return {'configured':bool(subtitle_config().get('key')), **subtitle_account_status()}
    if mode=='subtitles-login':
        credentials=json.load(sys.stdin)
        username=credentials.get('username','').strip();password=credentials.get('password','')
        if not username or not password:raise ValueError('Ingresá usuario y contraseña de OpenSubtitles.com.')
        response=subtitle_api('login',body={'username':username,'password':password},anonymous=True)
        if not response.get('token') or response.get('base_url') not in ('api.opensubtitles.com','vip-api.opensubtitles.com'):
            raise ValueError('Respuesta de inicio de sesión no válida.')
        save_subtitle_session({'token':response['token'],'base_url':response['base_url'],'username':username,'user':response.get('user',{})})
        try:return subtitle_account_status(refresh=True)
        except ValueError as error:return {**subtitle_account_status(), 'quota_error':str(error)}
    if mode=='subtitles-logout':
        if subtitle_session().get('token'):
            try:subtitle_api('logout',method='DELETE')
            except ValueError:pass
        subtitle_session_path().unlink(missing_ok=True)
        return subtitle_account_status()
    if mode=='subtitles-quota':return subtitle_account_status(refresh=True)
    if mode=='subtitles-save':
        key=json.load(sys.stdin).get('key','').strip()
        if not key: key=subtitle_config().get('key','')
        if not key or len(key)>4096 or not re.fullmatch(r'[A-Za-z0-9_.-]+',key):raise ValueError('Ingresá una clave API válida.')
        path=Path(os.environ.get('XDG_CONFIG_HOME',str(Path.home()/'.config')))/'projektor/opensubtitles.json';path.parent.mkdir(parents=True,exist_ok=True)
        if path.exists():
            backup=audit_backup()
            shutil.copy2(path,backup[2]/'opensubtitles.json');os.chmod(backup[2]/'opensubtitles.json',0o600)
            audit_finish(backup,'Actualizada configuración local de OpenSubtitles; contenido privado.')
        fd,temp=tempfile.mkstemp(dir=path.parent,prefix='.opensubtitles-')
        try:
            os.fchmod(fd,0o600)
            with os.fdopen(fd,'w') as f:json.dump({'key':key},f)
            os.replace(temp,path)
        finally:
            if os.path.exists(temp):os.unlink(temp)
        db=connect()
        with db:db.execute("UPDATE auto_pending SET next_attempt=0 WHERE status!='Completado'")
        db.close()
        return {'message':'Clave de OpenSubtitles guardada en este equipo.'}
    if mode=='subtitles-test':
        subtitle_api('subtitles',{'imdb_id':'88763','languages':'es'})
        return {'message':'Conexión con OpenSubtitles verificada.'}
    raise ValueError('Operación desconocida')

def normalized_title(text):
    text=unicodedata.normalize('NFKD',text.casefold())
    return ''.join(c for c in text if c.isalnum() and not unicodedata.combining(c))

def automatic_metadata(db,row):
    if row['kind']=='Episode':row=db.execute('SELECT * FROM media WHERE id=?',(row['parent_id'],)).fetchone()
    if row is None or row['kind'] not in ('Movie','Series'):return 'No corresponde'
    if db.execute('SELECT 1 FROM metadata_overrides WHERE path=?',(row['path'],)).fetchone():return 'Metadatos conservados'
    item=json.loads(row['data']);year=str(item.get('ProductionYear') or '')
    if item.get('Overview') and item.get('LocalPoster'):return 'Metadatos locales conservados'
    title=item['Name'];title=re.sub(r'\s*'+re.escape(year)+r'\s*$','',title).strip() if year else title
    editionless=re.sub(r"(?i)\b(?:extended(?:\s+and\s+unrated)?|unrated|unrated|remastered|director['’]?s\s+cut|theatrical\s+cut)\b",' ',title)
    title=' '.join(editionless.split()).strip(' -') or title
    kind='movie' if row['kind']=='Movie' else 'tv';params={'query':title,'include_adult':'false'}
    if year:params['primary_release_year' if kind=='movie' else 'first_air_date_year']=year
    candidates=api('search/'+kind,params).get('results',[])
    matches={i['id']:i for i in candidates if normalized_title(title) in [normalized_title(i.get(k,'')) for k in ('title','original_title','name','original_name')] and (not year or (i.get('release_date') or i.get('first_air_date') or '')[:4]==year)}
    if not matches and metadata_language() != 'en-US':
        candidates=api('search/'+kind,params,language='en-US').get('results',[])
        matches={i['id']:i for i in candidates if normalized_title(title) in [normalized_title(i.get(k,'')) for k in ('title','original_title','name','original_name')] and (not year or (i.get('release_date') or i.get('first_air_date') or '')[:4]==year)}
    if len(matches)!=1:return 'Revisar identificación: coincidencia incierta'
    metadata_command(db,'metadata-apply',[row['id'],str(next(iter(matches))),'automatic'])
    return 'Metadatos y carátulas descargados'

def automatic_subtitle(path):
    result=subprocess.run(['ffprobe','-v','error','-show_streams','-of','json',str(path)],capture_output=True,timeout=30,check=True)
    streams=json.loads(result.stdout).get('streams',[])
    for stream in streams:
        language=(stream.get('tags',{}).get('language') or '').lower()
        if stream.get('codec_type')=='subtitle' and language in ('spa','es','esp'):return 'Subtítulos españoles integrados'
    for candidate in path.parent.iterdir():
        if candidate.suffix.lower() not in ('.srt','.ass','.ssa','.vtt') or not candidate.is_file() or not candidate.stat().st_size:continue
        if candidate.stem.casefold()==path.stem.casefold():return 'Subtítulo externo conservado'
        if candidate.stem.casefold().startswith(path.stem.casefold()+'.') and re.search(r'(?i)(?:\.|\b)(?:es|spa|esp|spanish|latino)(?:\.|\b)',candidate.name[len(path.stem):]):return 'Subtítulos españoles externos'
    audios=[s for s in streams if s.get('codec_type')=='audio']
    if audios and all((s.get('tags',{}).get('language') or '').lower() in ('spa','es','esp') for s in audios):return 'Audio en español'
    size=path.stat().st_size
    if size<131072:return 'Archivo demasiado pequeño para buscar por huella'
    total=size
    with path.open('rb') as f:
        for offset in (0,size-65536):
            f.seek(offset);total+=sum(v[0] for v in struct.iter_unpack('<Q',f.read(65536)))
    fingerprint=f'{total & 0xffffffffffffffff:016x}'
    results=subtitle_api('subtitles',{'languages':'es','moviehash':fingerprint}).get('data',[])
    matches=[i['attributes'] for i in results if i.get('attributes',{}).get('moviehash_match') and i['attributes'].get('language')=='es' and i['attributes'].get('files') and not i['attributes'].get('ai_translated') and not i['attributes'].get('machine_translated')]
    if not matches:return 'No hay subtítulo español con coincidencia exacta'
    matches.sort(key=lambda i:('latino' not in i.get('release','').lower(),-int(i.get('download_count') or 0)))
    download=subtitle_api('download',body={'file_id':matches[0]['files'][0]['file_id'],'sub_format':'srt'})
    url=urllib.parse.urlparse(download['link'])
    if url.scheme!='https' or not (url.hostname=='opensubtitles.com' or (url.hostname or '').endswith('.opensubtitles.com')):raise ValueError('Enlace de subtítulos inválido')
    data=subtitle_file(download['link'])
    if len(data)>5_000_000 or b'-->' not in data:raise ValueError('Subtítulo descargado inválido')
    text=data.decode('utf-8-sig') if data.startswith(b'\xef\xbb\xbf') else None
    if text is None:
        try:text=data.decode('utf-8')
        except UnicodeDecodeError:text=data.decode('cp1252')
    target=path.with_name(path.stem+'.spa.projektor.srt')
    fd,temp=tempfile.mkstemp(dir=path.parent,prefix='.projektor-sub-',suffix='.tmp')
    try:
        with os.fdopen(fd,'w',encoding='utf-8') as f:f.write(text);f.flush();os.fsync(f.fileno())
        # Publicación exclusiva: nunca se reemplaza un subtítulo del usuario.
        os.link(temp,target)
    except FileExistsError:return 'Subtítulo existente conservado'
    finally:os.unlink(temp)
    return 'Subtítulo español descargado'

def auto_tick(db, now=None, settle=60):
    now=time.time() if now is None else now
    known={r[0] for r in db.execute('SELECT path FROM media')};roots=folders(db);pending={r['path']:r for r in db.execute('SELECT * FROM auto_pending')};ready=[]
    for folder in roots:
        if folder['category']=='music' or not Path(folder['path']).is_dir():continue
        root=Path(folder['path'])
        for directory,dirs,files in os.walk(root):
            dirs[:]=[d for d in dirs if not d.startswith('.') and d.lower() not in SKIP and not d.endswith('.trickplay') and not Path(directory,d).is_symlink() and not any(str(Path(directory,d))==f['path'] for f in roots if f['id']!=folder['id'])]
            for name in files:
                path=Path(directory)/name
                if path.suffix.lower() not in VIDEO or path.is_symlink() or path.stem.lower() in ('sample','trailer'):continue
                key=str(path);old=pending.get(key)
                if key in known and old is None:continue
                try: stat=path.stat()
                except OSError: continue
                if old is None or old['size']!=stat.st_size or old['mtime']!=stat.st_mtime:
                    db.execute('INSERT INTO auto_pending VALUES(?,?,?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET size=excluded.size,mtime=excluded.mtime,stable_since=excluded.stable_since,next_attempt=0,status=excluded.status',(key,stat.st_size,stat.st_mtime,now,0,'Esperando a que termine la copia',folder['id']));continue
                if old['status']=='Completado' or old['next_attempt']>now:continue
                if stat.st_size and now-old['stable_since']>=settle and now-stat.st_mtime>=settle:ready.append((key,folder))
    db.commit();changed=False
    for key,folder in ready[:5]:
        try:
            check=subprocess.run(['ffprobe','-v','error','-show_entries','format=duration','-of','json',key],capture_output=True,timeout=25,check=True)
            if not number(json.loads(check.stdout).get('format',{}).get('duration')):raise ValueError('El archivo todavía no tiene una duración válida')
            current=Path(key).stat()
            expected=db.execute('SELECT size,mtime FROM auto_pending WHERE path=?',(key,)).fetchone()
            if expected is None or (current.st_size,current.st_mtime)!=(expected['size'],expected['mtime']):
                continue
            if key not in known:
                scan(db,only_paths={key},only_folders={folder['id']});changed=True
            row=db.execute('SELECT * FROM media WHERE path=?',(key,)).fetchone()
            if row is None:raise ValueError('No se pudo incorporar el archivo')
            if folder['category']=='musicvideos':status='Completado'
            else:
                meta=automatic_metadata(db,row);changed=True
                sub=automatic_subtitle(Path(key))
                status='Completado' if not meta.startswith('Revisar') else meta
                db.execute('UPDATE folders SET status=? WHERE id=?',(meta+' · '+sub,folder['id']))
            db.execute('UPDATE auto_pending SET status=?,next_attempt=? WHERE path=?',(status,now+86400,key));db.commit()
        except (OSError,ValueError,subprocess.SubprocessError) as error:
            message=str(error) if isinstance(error,ValueError) else 'Archivo incompleto, no disponible o error de lectura'
            db.execute('UPDATE auto_pending SET status=?,next_attempt=? WHERE path=?',(message,now+300,key));db.execute('UPDATE folders SET status=? WHERE id=?',(message,folder['id']));db.commit()
    sagas = complete_sagas(db)
    changed = changed or sagas['checked'] > 0
    return {'changed':changed,'pending':db.execute("SELECT count(*) FROM auto_pending WHERE status!='Completado'").fetchone()[0]}


def subtitle_title(db, identifier):
    row=db.execute("SELECT * FROM media WHERE id=?", (identifier,)).fetchone()
    if row is None or row['kind'] not in ('Movie','Episode'):
        raise ValueError('El título no está disponible.')
    path=Path(row['path'])
    if not path.is_file(): raise ValueError('El archivo no está disponible.')
    return path


def subtitle_inventory(path):
    result=subprocess.run(['ffprobe','-v','error','-show_streams','-of','json',str(path)],
                          capture_output=True,timeout=30,check=True)
    streams=json.loads(result.stdout).get('streams',[])
    current=[]
    for stream in streams:
        if stream.get('codec_type')=='subtitle':
            current.append({'name':str(stream.get('tags',{}).get('title') or stream.get('tags',{}).get('language') or 'Sin idioma'),
                            'format':stream.get('codec_name',''), 'external':False})
    for candidate in sorted(path.parent.iterdir()):
        if candidate.is_symlink() or not candidate.is_file() or candidate.suffix.lower() not in ('.srt','.ass','.ssa','.vtt','.sub','.idx'):
            continue
        if candidate.stem.casefold()==path.stem.casefold() or candidate.stem.casefold().startswith(path.stem.casefold()+'.'):
            current.append({'name':candidate.name, 'format':candidate.suffix[1:], 'external':True})
    return current


def manual_subtitles(mode, args, db):
    path=subtitle_title(db,args[0])
    if mode=='subtitles-list':
        return {'current':subtitle_inventory(path), 'filename':path.name}
    language=args[1]
    if language not in ('es','en','pt-br','pt'):
        raise ValueError('Idioma de subtítulos no válido.')
    if mode=='subtitles-search':
        query=args[2].strip()
        if not query or len(query)>250: raise ValueError('Ingresá un título para buscar.')
        page=max(1,min(100,int(args[3]))) if len(args)>3 else 1
        response=subtitle_api('subtitles',{'query':query,'languages':language,'page':page,'order_by':'download_count','order_direction':'desc'})
        results=[]
        for result in response.get('data',[]):
            entry=result.get('attributes',{})
            feature=entry.get('feature_details',{})
            for file in entry.get('files',[]):
                file_id=file.get('file_id')
                if not isinstance(file_id,int) or file_id<=0: continue
                results.append({'file_id':file_id, 'name':entry.get('release') or file.get('file_name') or feature.get('title') or 'Sin nombre',
                                'title':feature.get('title',''), 'year':feature.get('year',''),
                                'language':entry.get('language',language), 'downloads':entry.get('download_count',0),
                                'hearing_impaired':bool(entry.get('hearing_impaired')),
                                'machine_translated':bool(entry.get('ai_translated') or entry.get('machine_translated')),
                                'fps':entry.get('fps','')})
        return {'results':results,'page':page,'total_pages':int(response.get('total_pages') or 1)}
    if mode!='subtitles-download': raise ValueError('Operación desconocida')
    file_id=int(args[2])
    if file_id<=0: raise ValueError('Subtítulo no válido.')
    target=path.with_name(path.stem+'.'+language+'.os-'+str(file_id)+'.srt')
    if target.exists() or target.is_symlink(): raise ValueError('Este subtítulo ya existe; no se reemplazó.')
    download=subtitle_api('download',body={'file_id':file_id,'sub_format':'srt'})
    url=urllib.parse.urlparse(download['link'])
    if url.scheme!='https' or not (url.hostname=='opensubtitles.com' or (url.hostname or '').endswith('.opensubtitles.com')):
        raise ValueError('Enlace de subtítulos inválido')
    data=subtitle_file(download['link'])
    if len(data)>5_000_000 or b'-->' not in data: raise ValueError('Subtítulo descargado inválido')
    try: text=data.decode('utf-8-sig')
    except UnicodeDecodeError: text=data.decode('cp1252')
    fd,temp=tempfile.mkstemp(dir=path.parent,prefix='.projektor-sub-',suffix='.tmp')
    try:
        with os.fdopen(fd,'w',encoding='utf-8') as output:
            output.write(text);output.flush();os.fsync(output.fileno())
        os.link(temp,target)
    except FileExistsError:
        raise ValueError('Este subtítulo ya existe; no se reemplazó.') from None
    finally:
        os.unlink(temp)
    return {'message':'Subtítulo guardado. Elegilo en la pista de subtítulos al reproducir.',
            'current':subtitle_inventory(path),'filename':path.name,
            'remaining_downloads':download.get('remaining'), 'reset_time':download.get('reset_time_utc')}


def prepare_catalog_thumbnails(db):
    """Prepara imágenes nuevas fuera de la interfaz; los fallos no bloquean el escaneo."""
    cache = Path(os.environ.get('XDG_CACHE_HOME', str(Path.home()/'.cache')))/'projektor/thumbnails-v1'
    cache.mkdir(parents=True, exist_ok=True)
    with (cache/'.prepare.lock').open('a') as guard:
        try: fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError: return
        state_path = cache/'.prepared.json'
        try: state = json.loads(state_path.read_text())
        except (OSError, ValueError): state = {}
        done = set(state.get('done', [])); retry = state.get('retry', {})
        paths = set()
        def collect(value):
            if isinstance(value, dict):
                for v in value.values(): collect(v)
            elif isinstance(value, list):
                for v in value: collect(v)
            elif isinstance(value, str) and Path(value).is_absolute() and len(Path(value).parts) > 2 and Path(value).suffix.lower() in ('.jpg','.jpeg','.png','.webp','.image'):
                paths.add(value)
        for table in ('media','collections','metadata_overrides'):
            for row in db.execute('SELECT data FROM '+table):
                try: collect(json.loads(row[0]))
                except (ValueError, TypeError): continue
        now = time.time()
        pending = sorted(p for p in paths-done if retry.get(p, 0) <= now)[:128]
        if not pending: return
        binary = os.environ.get('PROJEKTOR_EXECUTABLE') or str(Path.home()/'.local/bin/projektor')
        if not Path(binary).is_file(): return
        fd, manifest = tempfile.mkstemp(dir=cache, prefix='.pending-', suffix='.json')
        try:
            with os.fdopen(fd, 'w') as output: json.dump(pending, output)
            result = subprocess.run([binary,'--prepare-thumbnails',manifest], capture_output=True,
                                    text=True, timeout=180, check=True)
            report = json.loads(result.stdout)
            if report.get('total') != len(pending): raise ValueError('Informe de miniaturas incompleto')
            failed = set(report['failed'])
            done.update(set(pending)-failed)
            for path in pending:
                if path in failed: retry[path] = now + 3600
                else: retry.pop(path, None)
            fd, temporary = tempfile.mkstemp(dir=cache, prefix='.prepared-')
            try:
                with os.fdopen(fd, 'w') as output:
                    json.dump({'done':sorted(done & paths),'retry':{p:t for p,t in retry.items() if p in paths}}, output)
                os.replace(temporary,state_path)
            finally:
                if os.path.exists(temporary): os.unlink(temporary)
            print('Miniaturas automáticas: '+str(len(pending)-len(failed))+' preparadas; '+str(len(failed))+' pendientes de reintento', file=sys.stderr)
        finally: os.unlink(manifest)
