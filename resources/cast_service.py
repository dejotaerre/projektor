"""Servicio local de transmisión; la interfaz solo conecta sus controles."""
import json, os, queue, signal, socket, sqlite3, subprocess, sys, tempfile, threading, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
DATA = Path(os.environ.get('XDG_DATA_HOME', str(Path.home()/'.local/share')))/'projektor'
STATE = Path(os.environ.get('XDG_STATE_HOME', str(Path.home()/'.local/state')))/'projektor'
RUNTIME = Path(os.environ.get('XDG_RUNTIME_DIR', '/tmp/projektor-'+str(os.getuid())))/'projektor'
SOCKET = RUNTIME/'cast.sock'

def atomic(path, value):
    path.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(dir=path.parent,prefix='.cast-')
    try:
        os.fchmod(fd,0o600)
        with os.fdopen(fd,'w') as f:json.dump(value,f,ensure_ascii=False)
        os.replace(tmp,path)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)

def catalog():
    result=subprocess.run([sys.executable,str(ROOT/'catalog.py'),'query'],capture_output=True,timeout=30,check=True)
    return json.loads(result.stdout)['items']

def successors(current, items, db, visited):
    available={i['Path']:i for i in items if i.get('Path') and not i.get('Unavailable') and i['Path'] not in visited}
    if current.get('Type')=='Episode':
        row=db.execute('SELECT parent_id,season,episode FROM media WHERE path=?',(current['Path'],)).fetchone()
        if not row:return [],'episodes'
        paths=[r[0] for r in db.execute("SELECT path FROM media WHERE kind='Episode' AND parent_id=? AND (season>? OR (season=? AND episode>?)) ORDER BY season,episode,path",(row[0],row[1],row[1],row[2]))]
        return [available[p] for p in paths if p in available],'episodes'
    if current.get('Type')!='Movie' or current.get('MediaCategory')=='MusicVideo':return [],'single'
    sets=db.execute('SELECT collection_id FROM collection_members WHERE path=? ORDER BY collection_id',(current['Path'],)).fetchall()
    for (collection,) in sets:
        paths=[r[0] for r in db.execute('SELECT path FROM collection_members WHERE collection_id=? ORDER BY position,path',(collection,))]
        if current['Path'] in paths:
            rest=[available[p] for p in paths[paths.index(current['Path'])+1:] if p in available and available[p].get('Type')=='Movie']
            if rest:return rest,'collection'
    genres=set(current.get('Genres',[]))
    movies=[i for i in available.values() if i.get('Type')=='Movie' and i.get('MediaCategory')!='MusicVideo']
    movies.sort(key=lambda i:(-len(genres.intersection(i.get('Genres',[]))),-float(i.get('CommunityRating') or 0),i.get('Name','')))
    return movies[:1],'recommended'

def next_tracks(request, previous, upcoming):
    # Conserva preferencias por idioma; los índices físicos cambian entre archivos.
    result=dict(request);result.update(path=upcoming['Path'],title=upcoming['Name'],start=0,audio=-1,subtitle=-1)
    probe=lambda p:json.loads(subprocess.run([sys.executable,str(ROOT/'cast.py'),'probe',p],capture_output=True,check=True,timeout=30).stdout)['tracks']
    old=probe(previous['Path']);new=probe(upcoming['Path'])
    for kind in ['audio','subtitle']:
        selected=next((t for t in old if t['kind']==kind and t['index']==request.get(kind)),None)
        language=(selected or {}).get('label','').split(' · ')[0]
        candidates=[t for t in new if t['kind']==kind]
        chosen=next((t for t in candidates if language and t.get('label','').split(' · ')[0]==language),None)
        if chosen:result[kind]=chosen['index']
        elif kind=='audio' and candidates:result[kind]=candidates[0]['index']
    return result

class Service:
    def __init__(self):
        self.events=queue.Queue();self.clients=set();self.clients_lock=threading.Lock()
        self.child=None;self.last_status={};self.request={};self.item={};self.visited=set();self.pending=[]
        self.autoplay=True;self.stopping=False;self.finished=False;self.snapshot={'event':'ended','active':False};self.last_progress=0
    def publish(self, value):
        value.update(active=self.child is not None,path=self.request.get('path',''),title=self.request.get('title',''),item=self.item,host=self.request.get('host',''),device_name=self.request.get('device_name',self.request.get('host','TV')),autoplay=self.autoplay,up_next=[i['Name'] for i in self.pending[:5]])
        self.snapshot=value;atomic(STATE/'cast-session.json',value)
        data=(json.dumps(value,ensure_ascii=False)+'\n').encode()
        with self.clients_lock:
            for client in list(self.clients):
                try:
                    if client.send(data, socket.MSG_DONTWAIT) != len(data):self.clients.discard(client);client.shutdown(socket.SHUT_RDWR)
                except OSError:self.clients.discard(client)
    def save_progress(self, value):
        if not value.get('valid') or float(value.get('duration',0))<=0:return
        path=STATE/'cast-progress.json'
        try:positions=json.loads(path.read_text())
        except (OSError,ValueError):positions={}
        previous=positions.get(self.request['path'],{})
        positions[self.request['path']]={**previous,'seconds':value['position'],'duration':value['duration'],'finished':value.get('finished',False),'hidden':False,'updated':int(time.time()),'item':self.item}
        atomic(path,positions)
    def refresh_queue(self):
        items=catalog()
        self.item=next((i for i in items if i.get('Path')==self.request['path']),self.item or {'Path':self.request['path'],'Name':self.request.get('title',''),'Type':'Movie'})
        with sqlite3.connect('file:'+str(DATA/'library.sqlite')+'?mode=ro',uri=True) as db:
            self.pending,self.reason=successors(self.item,items,db,self.visited)
    def launch(self):
        self.last_status={};self.visited.add(self.request['path']);self.refresh_queue();self.stopping=False;self.finished=False
        self.child=subprocess.Popen([sys.executable,'-u',str(ROOT/'cast.py')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True)
        child=self.child
        child.stdin.write(json.dumps(self.request)+'\n');child.stdin.flush()
        def read():
            for line in child.stdout:
                try:self.events.put(('worker',child,json.loads(line)))
                except ValueError:pass
            child.wait();self.events.put(('exit',child,None))
        threading.Thread(target=read,daemon=True).start()
        self.publish({'event':'message','message':'Preparing playback'})
    def control(self, value):
        action=value.get('command')
        if action=='attach':self.publish(dict(self.snapshot));return
        if action=='start':
            if self.child:raise ValueError('A cast session is already active. Stop it before starting another.')
            request=value['request'];path=str(Path(request['path']).absolute())
            if not Path(path).is_file():raise ValueError('Media file is unavailable.')
            self.request={**request,'path':path};self.item={};self.visited=set();self.autoplay=bool(request.get('autoplay',True));self.launch();return
        if action=='autoplay':self.autoplay=bool(value.get('enabled'));self.publish(dict(self.snapshot));return
        if self.child:
            if action=='stop':
                self.save_progress(self.last_status);self.stopping=True
            if action=='next':self.stopping=False;self.finished=True;value={'command':'stop'}
            self.child.stdin.write(json.dumps(value)+'\n');self.child.stdin.flush()
    def connection(self, conn):
        conn.settimeout(3)
        with self.clients_lock:self.clients.add(conn)
        try:
            conn.settimeout(None)
            for line in conn.makefile('r'):
                if len(line)>65536:break
                try:self.events.put(('command',None,json.loads(line)))
                except ValueError:break
        finally:
            with self.clients_lock:self.clients.discard(conn)
            conn.close()
    def run(self):
        subprocess.run([sys.executable,str(ROOT/'cast.py'),'cleanup'],capture_output=True,timeout=20,check=True)
        RUNTIME.mkdir(parents=True,exist_ok=True);os.chmod(RUNTIME,0o700);SOCKET.unlink(missing_ok=True)
        listener=socket.socket(socket.AF_UNIX);listener.bind(str(SOCKET));os.chmod(SOCKET,0o600);listener.listen()
        def accept():
            while True:
                try:conn,_=listener.accept()
                except OSError:return
                threading.Thread(target=self.connection,args=(conn,),daemon=True).start()
        threading.Thread(target=accept,daemon=True).start()
        signal.signal(signal.SIGTERM,lambda *_:self.events.put(('quit',None,None)))
        self.publish({'event':'ended','active':False})
        try:
            while True:
                kind,child,value=self.events.get()
                try:
                    if kind=='quit':break
                    if kind=='command':self.control(value)
                    elif child is self.child and kind=='worker':
                        if value.get('event')=='ended':continue
                        if value.get('event')=='status':
                            self.last_status=value
                            self.finished=self.finished or value.get('finished',False)
                            if time.monotonic()-self.last_progress>5 or self.finished:
                                self.save_progress(value);self.last_progress=time.monotonic()
                        self.publish(value)
                    elif child is self.child and kind=='exit':
                        self.child=None
                        if self.finished and not self.stopping and self.autoplay and self.pending:
                            upcoming=self.pending[0];self.request=next_tracks(self.request,self.item,upcoming);self.item=upcoming;self.launch()
                        else:self.publish({'event':'ended','active':False})
                except Exception as error:self.publish({'event':'error','message':str(error)})
        finally:
            if self.child:
                self.child.terminate()
                try:self.child.wait(timeout=12)
                except subprocess.TimeoutExpired:self.child.kill();self.child.wait()
            self.child=None;self.publish({'event':'ended','active':False});listener.close();SOCKET.unlink(missing_ok=True)

def client():
    first=json.loads(sys.stdin.readline())
    subprocess.run(['systemctl','--user','start','projektor-cast.service'],check=True)
    conn=socket.socket(socket.AF_UNIX)
    for _ in range(60):
        try:conn.connect(str(SOCKET));break
        except (OSError,FileNotFoundError):time.sleep(.1)
    else:raise ValueError('Could not connect to the cast service.')
    command={'command':'attach'} if first.pop('attach',False) else {'command':'start','request':first}
    conn.sendall((json.dumps(command)+'\n').encode())
    def write():
        try:
            for line in sys.stdin:conn.sendall(line.encode())
        finally:
            try:conn.shutdown(socket.SHUT_RDWR)
            except OSError:pass
    threading.Thread(target=write,daemon=True).start()
    try:
        for line in conn.makefile('r'):
            print(line.strip(),flush=True)
            if json.loads(line).get('event')=='ended':break
    except (OSError,BrokenPipeError):pass
    finally:conn.close()

if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='client':client()
    else:Service().run()
