import hashlib
import json
import math
import os
import re
import sqlite3
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

# El escáner solo lee las carpetas multimedia. Toda escritura queda en la base propia.
VIDEO = {'.mkv', '.mp4', '.m4v', '.avi', '.mov', '.webm', '.mpeg', '.mpg', '.ts', '.m2ts', '.wmv'}
SKIP = {'extras', 'trailers', 'samples', 'sample', '.trashes', '$recycle.bin', '@eadir'}

def identity(path, kind):
    return hashlib.sha256((kind + ':' + str(path)).encode()).hexdigest()[:32]

def connect():
    directory = Path(os.environ.get('XDG_DATA_HOME', str(Path.home() / '.local/share'))) / 'projektor'
    directory.mkdir(parents=True, exist_ok=True)
    db = sqlite3.connect(directory / 'library.sqlite', timeout=10)
    db.row_factory = sqlite3.Row
    if db.execute('PRAGMA user_version').fetchone()[0] > 5: raise ValueError('La base pertenece a una versión más reciente de Projektor')
    db.execute('PRAGMA foreign_keys=ON')
    if db.execute('PRAGMA user_version').fetchone()[0] == 0:
        db.execute('PRAGMA journal_mode=WAL')
        db.executescript('''
        CREATE TABLE IF NOT EXISTS folders (
          id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, kind TEXT NOT NULL CHECK(kind IN ('movies','series')),
          last_scan INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'Pendiente de escanear');
        CREATE TABLE IF NOT EXISTS media (
          id TEXT PRIMARY KEY, folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
          path TEXT NOT NULL UNIQUE, parent_id TEXT, kind TEXT NOT NULL, name TEXT NOT NULL,
          season INTEGER NOT NULL DEFAULT 0, episode INTEGER NOT NULL DEFAULT 0,
          available INTEGER NOT NULL DEFAULT 1, data TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS media_parent ON media(parent_id,season,episode,name);
        CREATE INDEX IF NOT EXISTS media_kind ON media(kind,name);
        PRAGMA user_version=1;
        ''')
    if db.execute('PRAGMA user_version').fetchone()[0] == 1:
        db.executescript("""
        CREATE TABLE IF NOT EXISTS metadata_overrides (
          path TEXT PRIMARY KEY, provider TEXT NOT NULL, provider_id TEXT NOT NULL,
          data TEXT NOT NULL, updated INTEGER NOT NULL);
        PRAGMA user_version=2;
        """)
    if db.execute('PRAGMA user_version').fetchone()[0] == 2:
        db.executescript("""
        CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, data TEXT NOT NULL);
        CREATE TABLE collection_members (
            collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
            path TEXT NOT NULL, position INTEGER NOT NULL,
            PRIMARY KEY(collection_id,path));
        CREATE INDEX collection_members_path ON collection_members(path);
        PRAGMA user_version=3;
        """)
    if db.execute('PRAGMA user_version').fetchone()[0] == 3:
        db.executescript("""
        ALTER TABLE folders ADD COLUMN category TEXT NOT NULL DEFAULT '';
        CREATE TABLE music_links (artist_id TEXT NOT NULL, album_id TEXT NOT NULL, PRIMARY KEY(artist_id,album_id));
        PRAGMA user_version=4;
        """)
    if db.execute('PRAGMA user_version').fetchone()[0] == 4:
        db.executescript("""
        CREATE TABLE auto_pending (path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime REAL NOT NULL,
          stable_since REAL NOT NULL, next_attempt REAL NOT NULL, status TEXT NOT NULL, folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE);
        PRAGMA user_version=5;
        """)
    db.execute('CREATE TABLE IF NOT EXISTS ratings_cache (path TEXT PRIMARY KEY, imdb_id TEXT NOT NULL, data TEXT NOT NULL, updated INTEGER NOT NULL)')
    db.execute("CREATE TABLE IF NOT EXISTS saga_checks (movie_id TEXT PRIMARY KEY, data TEXT, updated INTEGER NOT NULL, retry INTEGER NOT NULL DEFAULT 0)")
    db.execute("CREATE TABLE IF NOT EXISTS saga_links (path TEXT PRIMARY KEY, collection_id TEXT NOT NULL)")
    return db

def folders(db):
    return [dict(r) for r in db.execute('SELECT f.*, (SELECT COUNT(*) FROM media m WHERE m.folder_id=f.id AND m.kind NOT IN (\'Series\',\'MusicAlbum\',\'MusicArtist\')) AS count FROM folders f ORDER BY path')]

def nfo(path):
    try:
        if path.stat().st_size > 2_000_000:
            return {}
        root = ET.fromstring(path.read_bytes())
        result = {key: (root.findtext(key) or '').strip() for key in ('title', 'year', 'plot', 'rating', 'runtime', 'season', 'episode', 'showtitle')}
        result['genres'] = [e.text.strip() for e in root.findall('genre') if e.text and e.text.strip()]
        return result
    except (OSError, ET.ParseError, ValueError):
        return {}

def number(value, default=0):
    try:
        parsed = float(value)
        return parsed if math.isfinite(parsed) else default
    except (ValueError, TypeError):
        return default

def clean(text):
    text = re.sub(r'[._]', ' ', text)
    text = re.split(r'(?i)\b(?:S\d{1,2}(?:\s*-\s*S?\d{1,2})?|480p|720p|1080p|2160p|BluRay|WEBRip|WEB-DL|DVDRip|x264|x265|HEVC|REMUX)\b', text)[0]
    text = re.sub(r'\s*\((?:19|20)\d{2}\).*$', '', text)
    text = re.sub(r'\s+(?:19|20)\d{2}\s+.*$', '', text)
    return text.strip(' -[]') or 'Sin título'

def art(directory, stem=None, backdrop=False):
    names = []
    if stem:
        names += [stem + suffix for suffix in (('-fanart', '-backdrop') if backdrop else ('-poster', '-thumb', ''))]
    names += ['backdrop', 'fanart', 'landscape'] if backdrop else ['poster', 'folder', 'cover']
    for name in names:
        for extension in ('.jpg', '.png', '.jpeg', '.webp'):
            candidate = directory / (name + extension)
            if candidate.is_file():
                return str(candidate)
    return ''

def historic_metadata():
    state = Path(os.environ.get('XDG_STATE_HOME', str(Path.home() / '.local/state'))) / 'projektor/progress.json'
    try:
        return {path: entry.get('item') or {} for path, entry in json.loads(state.read_text()).items()}
    except (OSError, ValueError, AttributeError):
        return {}

def cached_art(item, backdrop=False):
    local = item.get('LocalBackdrop' if backdrop else 'LocalPoster', '')
    if local and Path(local).is_file(): return local
    tags = item.get('BackdropImageTags') or [] if backdrop else item.get('ImageTags') or {}
    tag = tags[0] if backdrop and tags else tags.get('Primary') if not backdrop else None
    if not tag:
        return ''
    p = Path(os.environ.get('XDG_CACHE_HOME', str(Path.home()/'.cache'))) / 'projektor/images' / (item.get('Id', '') + ('_Backdrop_' if backdrop else '_Primary_') + tag + '.jpg')
    return str(p) if p.is_file() else ''

def put(db, folder_id, item, parent=None, season=0, episode=0):
    previous = db.execute('SELECT data FROM media WHERE path=?', (item['Path'],)).fetchone()
    if previous:
        old = json.loads(previous['data'])
        for field in ('SeasonPosters', 'EpisodeStill'):
            if old.get(field): item[field] = old[field]
    item['AddedAt'] = (json.loads(previous['data']).get('AddedAt') or Path(item['Path']).stat().st_mtime) if previous else time.time()
    db.execute('''INSERT INTO media(id,folder_id,path,parent_id,kind,name,season,episode,available,data)
      VALUES(?,?,?,?,?,?,?,?,1,?) ON CONFLICT(path) DO UPDATE SET parent_id=excluded.parent_id,
      kind=excluded.kind,name=excluded.name,season=excluded.season,episode=excluded.episode,
      available=1,data=excluded.data''', (item['Id'],folder_id,item['Path'],parent,item['Type'],item['Name'],season,episode,json.dumps(item,ensure_ascii=False)))

AUDIO = {'.mp3', '.flac', '.m4a', '.ogg', '.opus', '.wav', '.aac', '.wma', '.ape', '.aiff'}

def put_music(db, folder_id, item):
    root = db.execute('SELECT path FROM folders WHERE id=?', (folder_id,)).fetchone()[0]
    artist_names = item.get('AlbumArtists') or item.get('Artists') or ['Artista desconocido']
    album_name = item.get('Album') or 'Sin álbum'
    album_path = item.get('AlbumPath') or str(Path(item['Path']).parent)
    album_id = identity(album_path, 'MusicAlbum')
    # La ruta sintética evita colisiones entre varios álbumes dentro de una misma carpeta.
    album = {'Id': album_id, 'Type': 'MusicAlbum', 'Path': 'music-album:'+album_id,
             'Name': album_name, 'Artists': artist_names, 'LocalPoster': item.get('LocalPoster',''),
             'ProductionYear': item.get('ProductionYear'), 'MediaCategory': 'Music'}
    put(db, folder_id, album)
    for name in artist_names:
        artist_id = identity(root+':'+name.casefold(), 'MusicArtist')
        artist = {'Id': artist_id, 'Type': 'MusicArtist', 'Path': 'music-artist:'+artist_id,
                  'Name': name, 'LocalPoster': item.get('ArtistPoster',''), 'MediaCategory': 'Music'}
        put(db, folder_id, artist)
        db.execute('INSERT OR IGNORE INTO music_links VALUES(?,?)', (artist_id, album_id))
    item['Type'] = 'Audio'; item['MediaCategory'] = 'Music'
    put(db, folder_id, item, album_id, int(item.get('ParentIndexNumber') or 1), int(item.get('IndexNumber') or 0))

def scan_music(db, folder):
    import subprocess
    root = Path(folder['path']); count = 0
    old = {r['path']: json.loads(r['data']) for r in db.execute("SELECT path,data FROM media WHERE folder_id=? AND kind='Audio'", (folder['id'],))}
    db.execute('UPDATE media SET available=0 WHERE folder_id=?', (folder['id'],))
    def walk_error(error): raise error
    for directory, dirs, files in os.walk(root, onerror=walk_error):
        dirs[:] = [d for d in dirs if not d.startswith('.') and not Path(directory,d).is_symlink()]
        for filename in files:
            path = Path(directory)/filename
            if path.suffix.lower() not in AUDIO or path.is_symlink(): continue
            stat = path.stat(); item = old.get(str(path))
            if not item or item.get('FileSize') != stat.st_size or item.get('FileMtime') != stat.st_mtime:
                try:
                    result = subprocess.run(['ffprobe','-v','error','-show_format','-of','json',str(path)],capture_output=True,timeout=25,check=True)
                    data = json.loads(result.stdout).get('format',{}); tags = {k.lower():v for k,v in data.get('tags',{}).items()}
                    item = {'Id':identity(path,'Audio'),'Path':str(path),'Name':tags.get('title') or path.stem,
                            'Artists':[tags.get('artist') or 'Artista desconocido'],
                            'AlbumArtists':[tags.get('album_artist') or tags.get('artist') or 'Artista desconocido'],
                            'Album':tags.get('album') or path.parent.name,'LocalPoster':art(path.parent),
                            'RunTimeTicks':number(data.get('duration'))*10000000,
                            'IndexNumber':int(number(tags.get('track','0').split('/')[0])),
                            'ParentIndexNumber':int(number(tags.get('disc','1').split('/')[0])),
                            'ProductionYear':int(number(tags.get('date','')[:4])) or None,
                            'FileSize':stat.st_size,'FileMtime':stat.st_mtime}
                except (subprocess.SubprocessError,ValueError):
                    if not item: continue
            put_music(db,folder['id'],item); count += 1
    db.execute('UPDATE folders SET last_scan=?,status=? WHERE id=?',(int(time.time()),str(count)+' pistas encontradas',folder['id']))
    return count

def scan(db, only_paths=None, only_folders=None):
    old = historic_metadata()
    total = 0
    errors = []
    registered = folders(db)
    for folder in registered:
        if only_folders is not None and folder['id'] not in only_folders: continue
        root = Path(folder['path'])
        if not root.is_dir():
            db.execute('UPDATE folders SET status=? WHERE id=?', ('No disponible; catálogo conservado', folder['id']))
            db.commit()
            errors.append(str(root) + ': no disponible')
            continue
        count = 0
        shows = {}
        try:
            db.execute('BEGIN')
            if folder.get('category') == 'music':
                total += scan_music(db,folder); db.commit(); continue
            if only_paths is None: db.execute('UPDATE media SET available=0 WHERE folder_id=?', (folder['id'],))
            def walk_error(error):
                raise error
            for directory, dirs, files in os.walk(root, followlinks=False, onerror=walk_error):
                dirs[:] = [d for d in dirs if not d.startswith('.') and d.lower() not in SKIP and not d.endswith('.trickplay') and not Path(directory, d).is_symlink() and not any(str(Path(directory,d))==f['path'] for f in registered if f['id']!=folder['id'])]
                directory = Path(directory)
                videos = [f for f in files if Path(f).suffix.lower() in VIDEO and Path(f).stem.lower() not in ('sample', 'trailer') and not Path(directory, f).is_symlink()]
                for filename in videos:
                    path = directory / filename
                    if only_paths is not None and str(path) not in only_paths: continue
                    # No se resuelven alias ni se renombran archivos: se conservan las rutas del progreso.
                    item_old = old.get(str(path), {})
                    metadata = nfo(path.with_suffix('.nfo'))
                    if not metadata and folder['kind'] == 'movies' and len(videos) == 1:
                        metadata = nfo(directory / 'movie.nfo')
                    parent = None
                    season = episode = 0
                    if folder['kind'] == 'series':
                        rel = path.relative_to(root)
                        show_dir = root / rel.parts[0] if len(rel.parts) > 1 else root
                        if show_dir not in shows:
                            show_meta = nfo(show_dir / 'tvshow.nfo')
                            show = {'Id': identity(show_dir, 'Series'), 'Type': 'Series', 'Path': str(show_dir),
                                    'Genres': show_meta.get('genres', []), 'Name': show_meta.get('title') or clean(show_dir.name), 'Overview': show_meta.get('plot',''),
                                    'LocalPoster': art(show_dir), 'LocalBackdrop': art(show_dir, backdrop=True)}
                            put(db, folder['id'], show)
                            shows[show_dir] = show
                        show = shows[show_dir]
                        parent = show['Id']
                        match = re.search(r'(?i)S(\d{1,2})[ ._-]*E(\d{1,3})|(\d{1,2})x(\d{1,3})', path.stem)
                        season = int(number(metadata.get('season')) or (int(match[1] or match[3]) if match else 0))
                        episode = int(number(metadata.get('episode')) or (int(match[2] or match[4]) if match else 0))
                        title = metadata.get('title') or item_old.get('LocalTitle') or item_old.get('Name') or (clean(path.stem[match.end():]) if match and path.stem[match.end():].strip(' .-_') else ('Episodio ' + str(episode) if episode else clean(path.stem)))
                        kind = 'Episode'
                    else:
                        kind = 'Movie'
                        guess = directory.name if len(videos) == 1 and directory != root and re.search(r'\((19|20)\d{2}\)',directory.name) else path.stem
                        title = metadata.get('title') or item_old.get('LocalTitle') or item_old.get('Name') or clean(guess)
                    year = int(number(metadata.get('year'))) or item_old.get('ProductionYear')
                    if not year:
                        year_match = re.search(r'\b((?:19|20)\d{2})\b', path.stem)
                        year = int(year_match[1]) if year_match else None
                    item = {'Genres': metadata.get('genres', []), 'Id': identity(path,kind), 'Type':kind, 'Path':str(path), 'Name':title,
                            'ProductionYear':year, 'Overview':metadata.get('plot') or item_old.get('Overview',''),
                            'CommunityRating':number(metadata.get('rating')) or item_old.get('CommunityRating'),
                            'RunTimeTicks':(number(metadata.get('runtime')) * 600_000_000) or item_old.get('RunTimeTicks'),
                            'LocalPoster':art(directory,path.stem) or (show['LocalPoster'] if parent else '') or cached_art(item_old),
                            'LocalBackdrop':art(directory,path.stem,True) or (show['LocalBackdrop'] if parent else '') or cached_art(item_old,True),
                            'ImageTags':{}, 'BackdropImageTags':[], 'UserData':{}}
                    if parent:
                        item.update(SeriesName=show['Name'], IndexNumber=episode, ParentIndexNumber=season)
                    put(db,folder['id'],item,parent,season,episode)
                    count += 1
            db.execute('UPDATE folders SET last_scan=?,status=? WHERE id=?',(int(time.time()),str(count)+' videos encontrados',folder['id']))
            db.commit()
            total += count
        except (OSError, sqlite3.Error) as error:
            db.rollback()
            db.execute('UPDATE folders SET status=? WHERE id=?', ('Error de lectura; catálogo conservado',folder['id']))
            db.commit()
            errors.append(str(root)+': '+str(error))
    return {'message': str(total)+' videos escaneados.' + (' Carpetas con incidencias: '+'; '.join(errors) if errors else ''), 'folders':folders(db)}

def series_aliases(db):
    # Agrupar únicamente identidades confirmadas; los nombres iguales no bastan.
    groups = {}
    for row in db.execute("SELECT id,path,data,available FROM media WHERE kind='Series' ORDER BY available DESC,id"):
        data = json.loads(row['data'])
        override = db.execute('SELECT data FROM metadata_overrides WHERE path=?', (row['path'],)).fetchone()
        if override: data.update(json.loads(override['data']))
        ids = data.get('ProviderIds') or {}
        key = next(((provider, str(ids[provider])) for provider in ('Tmdb', 'Tvdb', 'Imdb') if ids.get(provider)), ('local', row['id']))
        groups.setdefault(key, []).append(row['id'])
    return {identifier: members[0] for members in groups.values() for identifier in members}

def query(db, parent=None):
    aliases = series_aliases(db)

    if parent and db.execute("SELECT 1 FROM media WHERE id=? AND kind='MusicArtist'",(parent,)).fetchone():
        rows = db.execute('SELECT m.* FROM music_links l JOIN media m ON m.id=l.album_id WHERE l.artist_id=? AND m.available=1 ORDER BY m.name',(parent,))
    elif parent and db.execute('SELECT 1 FROM collections WHERE id=?',(parent,)).fetchone():
        rows = db.execute('SELECT m.* FROM collection_members cm JOIN media m ON m.path=cm.path WHERE cm.collection_id=? ORDER BY cm.position,m.name',(parent,))
    elif parent:
        canonical = aliases.get(parent, parent)
        members = [key for key, value in aliases.items() if value == canonical] or [parent]
        rows = db.execute('SELECT * FROM media WHERE parent_id IN (' + ','.join('?' for _ in members) + ') ORDER BY season,episode,name', members)
    else:
        rows = db.execute('SELECT * FROM media ORDER BY kind,name COLLATE NOCASE')
    folder_list = folders(db)
    availability = {f['id']: Path(f['path']).is_dir() for f in folder_list}
    categories = {f['id']: f.get('category','') for f in folder_list}
    overrides = {r['path']: json.loads(r['data']) for r in db.execute('SELECT path,data FROM metadata_overrides')}
    shows = {r['id']: overrides[r['path']] for r in db.execute("SELECT id,path FROM media WHERE kind='Series'") if r['path'] in overrides}
    items = []
    for row in rows:
        if not parent and row['kind'] == 'Series' and aliases.get(row['id'], row['id']) != row['id']:
            continue
        item = json.loads(row['data'])
        local_title = item.get('Name', '')
        item.update(overrides.get(row['path'], {}))
        rating = db.execute('SELECT * FROM ratings_cache WHERE path=?',(row['path'],)).fetchone()
        if rating and rating['imdb_id'] == (item.get('ProviderIds') or {}).get('Imdb',''):
            item['SourceRatings'] = json.loads(rating['data'])
        if row['kind'] == 'Episode' and row['parent_id']:
            item['SeriesId'] = aliases.get(row['parent_id'], row['parent_id'])
        item['LocalTitle'] = local_title
        if categories.get(row['folder_id']) == 'musicvideos': item['MediaCategory'] = 'MusicVideo'
        if row['parent_id'] in shows:
            show = shows[row['parent_id']]
            if show.get('Name'): item['SeriesName'] = show['Name']
            for field in ('LocalPoster', 'LocalBackdrop'):
                if show.get(field) and not item.get(field): item[field] = show[field]
        if item.get('EpisodeStill'): item['LocalBackdrop'] = item['EpisodeStill']
        item['Unavailable'] = not bool(row['available']) or not availability.get(row['folder_id'], False)
        items.append(item)
    if not parent:
        for row in db.execute('SELECT * FROM collections ORDER BY name COLLATE NOCASE'):
            item = json.loads(row['data'])
            item['ChildCount'] = db.execute('SELECT COUNT(*) FROM collection_members cm JOIN media m ON m.path=cm.path WHERE cm.collection_id=?',(row['id'],)).fetchone()[0]
            music_videos = db.execute("SELECT COUNT(*) FROM collection_members cm JOIN media m ON m.path=cm.path JOIN folders f ON f.id=m.folder_id WHERE cm.collection_id=? AND f.category='musicvideos'",(row['id'],)).fetchone()[0]
            if music_videos and music_videos == item['ChildCount']: item['MediaCategory'] = 'MusicVideo'
            if item['ChildCount'] >= 2 or music_videos:
                items.append(item)
    config = Path(os.environ.get('XDG_CONFIG_HOME',str(Path.home()/'.config')))/'projektor/settings.json'
    try: language=json.loads(config.read_text()).get('title_language',0)
    except (OSError,ValueError): language=0
    cache=Path(os.environ.get('XDG_DATA_HOME',str(Path.home()/'.local/share')))/'projektor/english-titles.json'
    try: titles=json.loads(cache.read_text())
    except (OSError,ValueError): titles={}
    try: title_overrides=json.loads((config.parent/'title-overrides.json').read_text())
    except (OSError,ValueError): title_overrides={}
    if not isinstance(title_overrides,dict): title_overrides={}
    for item in items:
        if item.get('Type') not in ('Movie','Series','BoxSet'):continue
        if item.get('MediaCategory')=='MusicVideo':continue
        item['LocalizedTitle']=item.get('Name','')
        kind='collection' if item['Type']=='BoxSet' else ('movie' if item['Type']=='Movie' else 'tv')
        identifier=(item.get('ProviderIds') or {}).get('Tmdb') or item.get('MetadataId','')
        english=item.get('EnglishTitle') or titles.get(kind+'/'+str(identifier),'')
        item['EnglishTitle']=english
        if language==0:item['Name']=english or item.get('OriginalTitle') or item['Name']
        elif language==2:item['Name']=item.get('OriginalTitle') or item['Name']
        # Las excepciones explícitas prevalecen sobre el idioma general del título.
        preferred=title_overrides.get(kind+'/'+str(identifier))
        if isinstance(preferred,str) and preferred.strip():item['Name']=preferred.strip()
    return {'items':items,'resume':[],'next_up':[],'local':True}

def next_episode(db, path):
    current = db.execute("SELECT parent_id,season,episode FROM media WHERE kind='Episode' AND path=?", (path,)).fetchone()
    if not current or not current['parent_id']:
        return None
    aliases = series_aliases(db)
    canonical = aliases.get(current['parent_id'], current['parent_id'])
    members = [key for key, value in aliases.items() if value == canonical] or [current['parent_id']]
    paths = [r['path'] for r in db.execute(
        "SELECT path FROM media WHERE kind='Episode' AND parent_id IN (" + ','.join('?' for _ in members) + ") AND available=1 "
        "AND (season>? OR (season=? AND episode>?)) ORDER BY season,episode,path",
        (*members, current['season'], current['season'], current['episode']))]
    items = {i['Path']: i for i in query(db, current['parent_id'])['items'] if i.get('Path') and not i.get('Unavailable')}
    return next((items[p] for p in paths if p in items and Path(p).is_file()), None)

def next_autoplay(db, path):
    row = db.execute('SELECT kind FROM media WHERE path=?', (path,)).fetchone()
    if not row:
        return None
    if row['kind'] == 'Episode':
        return next_episode(db, path)
    if row['kind'] != 'Movie':
        return None
    navigation = playback_navigation(db, path)
    if (navigation.get('current') or {}).get('MediaCategory') == 'MusicVideo':
        return None
    if navigation['kind'] == 'collection':
        if navigation['next']:
            return navigation['next']
        # Evita volver a una película de la saga que acaba de terminar.
        excluded = {r['path'] for r in db.execute(
            'SELECT path FROM collection_members WHERE collection_id IN '
            '(SELECT collection_id FROM collection_members WHERE path=?)', (path,))}
        return recommended_movie(db, path, excluded)
    return None

def recommended_movie(db, path, excluded=()):
    all_items = query(db)['items']
    current = next((i for i in all_items if i.get('Path') == path), {})
    genres = set(current.get('Genres', []))
    movies = [i for i in all_items if i.get('Type') == 'Movie'
              and i.get('MediaCategory') != 'MusicVideo'
              and i.get('Path') != path and i.get('Path') not in excluded
              and not i.get('Unavailable') and Path(i.get('Path', '')).is_file()]
    movies.sort(key=lambda i: (-len(genres.intersection(i.get('Genres', []))),
                              -float(i.get('CommunityRating') or 0), i.get('Name', '')))
    return movies[0] if movies else None

def playback_navigation(db, path):
    row=db.execute('SELECT * FROM media WHERE path=?',(path,)).fetchone()
    result={'previous':None,'next':None,'seasons':[],'season':None,'kind':'none'}
    if not row:return result
    result['current']=next((i for i in query(db,row['parent_id'] if row['kind']=='Episode' else None)['items'] if i.get('Path')==path),None)
    if row['kind']=='Episode':
        items=query(db,row['parent_id'])['items']
        ordered=sorted((i for i in items if i.get('Type')=='Episode'),key=lambda i:(i.get('ParentIndexNumber') or 0,i.get('IndexNumber') or 0,i.get('Path','')))
        result.update(kind='episodes',season=row['season'])
    elif row['kind']=='Movie':
        # Ignora sagas de una sola película y prioriza la saga más amplia si hay solapamientos.
        collections=db.execute('SELECT cm.collection_id FROM collection_members cm '
            'JOIN media m ON m.path=cm.path WHERE m.kind="Movie" '
            'AND cm.collection_id IN (SELECT collection_id FROM collection_members WHERE path=?) '
            'GROUP BY cm.collection_id HAVING COUNT(*) >= 2 '
            'ORDER BY COUNT(*) DESC,cm.collection_id',(path,)).fetchall()
        if collections:
            ordered=[i for i in query(db,collections[0][0])['items'] if i.get('Type')=='Movie']
            result['kind']='collection'
        else:
            result.update(kind='recommended',next=recommended_movie(db,path))
            return result
    else:return result
    available=lambda i:not i.get('Unavailable') and Path(i.get('Path','')).is_file()
    index=next((n for n,i in enumerate(ordered) if i.get('Path')==path),None)
    if index is not None:
        result['previous']=next((i for i in reversed(ordered[:index]) if available(i)),None)
        result['next']=next((i for i in ordered[index+1:] if available(i)),None)
    if result['kind']=='episodes':
        seasons={}
        for i in ordered:
            number=i.get('ParentIndexNumber')
            if number is not None and available(i):seasons.setdefault(number,i)
        result['seasons']=[{'number':n,'item':i} for n,i in sorted(seasons.items())]
    return result

def main():
    db = connect()
    mode = sys.argv[1] if len(sys.argv)>1 else 'query'
    if mode == 'query': result = query(db, sys.argv[2] if len(sys.argv)>2 else None)
    elif mode == 'playback-navigation': result = playback_navigation(db,sys.argv[2])
    elif mode == 'next-episode': result = {'item': next_episode(db, sys.argv[2])}
    elif mode == 'next-autoplay': result = {'item': next_autoplay(db, sys.argv[2])}
    elif mode == 'folders': result = {'folders':folders(db)}
    elif mode == 'add':
        path = os.path.abspath(os.path.expanduser(sys.argv[2]))
        kind = sys.argv[3]
        if kind not in ('movies','series','music','musicvideos'): raise ValueError('Tipo de biblioteca inválido')
        if not Path(path).is_dir(): raise ValueError('La carpeta no está disponible')
        for existing in folders(db):
            resolved, previous = os.path.realpath(path), os.path.realpath(existing['path'])
            common = os.path.commonpath([resolved,previous])
            if resolved == previous: raise ValueError('La carpeta ya está incluida')
        db.execute('INSERT INTO folders(path,kind,category) VALUES(?,?,?)',(path,'series' if kind=='series' else 'movies',kind if kind in ('music','musicvideos') else ''));db.commit()
        result = {'message':'Carpeta añadida. Escaneá para incorporar los videos.','folders':folders(db)}
    elif mode == 'remove':
        db.execute('DELETE FROM folders WHERE id=?',(int(sys.argv[2]),));db.commit()
        result = {'message':'Carpeta retirada del catálogo; archivos y progreso conservados.','folders':folders(db)}
    elif mode in ('scan','auto-tick'):
        lock = Path(os.environ.get('XDG_DATA_HOME',str(Path.home()/'.local/share')))/'projektor/auto.lock'
        with lock.open('a') as guard:
            try: fcntl.flock(guard,fcntl.LOCK_EX|fcntl.LOCK_NB)
            except BlockingIOError: print(json.dumps({'changed':False,'message':'Ya hay un escaneo en curso.','folders':folders(db)})); return
            result=scan(db) if mode=='scan' else auto_tick(db)
    elif mode.startswith('subtitles-'): result = subtitle_command(mode)
    elif mode.startswith('metadata-'): result = metadata_command(db, mode, sys.argv[2:])
    else: raise ValueError('Operación desconocida')
    if mode in ('scan','auto-tick') or mode.startswith('metadata-'):
        try: prepare_catalog_thumbnails(db)
        except Exception as error: print('Preparación de miniaturas: '+str(error), file=sys.stderr)
    print(json.dumps(result,ensure_ascii=False))

if __name__ == '__main__':
    try: main()
    except Exception as error:
        print(str(error),file=sys.stderr)
        sys.exit(1)
