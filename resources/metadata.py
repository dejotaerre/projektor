# Funciones del proveedor; se ejecutan junto al catálogo local, sin modificar los medios.
import urllib.request
import urllib.parse
import urllib.error
import tempfile
import shutil
from datetime import datetime

def provider_config_path():
    return Path(os.environ.get('XDG_CONFIG_HOME', str(Path.home()/'.config'))) / 'projektor/metadata.json'

def provider_config():
    try:
        return json.loads(provider_config_path().read_text())
    except FileNotFoundError:
        return {}
    except (ValueError, OSError):
        raise ValueError('No se pudo leer la configuración de TMDB')

def audit_backup(db=None, config=False):
    stamp = datetime.now().strftime('%Y%m%d_%H%M%S_%f')
    root = Path(os.environ.get('XDG_STATE_HOME', str(Path.home()/'.local/state')))/'projektor'
    backup = root/'backups'/(stamp+'_PROJEKTOR_METADATOS')
    backup.mkdir(parents=True, mode=0o700)
    if db is not None:
        with sqlite3.connect(backup/'library.sqlite') as destination:
            db.backup(destination)
    if config and provider_config_path().exists():
        shutil.copy2(provider_config_path(), backup/'metadata.json')
        (backup/'metadata.json').chmod(0o600)
    return root, stamp, backup

def audit_finish(audit, message):
    root, stamp, backup = audit
    directory = root/'changes'
    directory.mkdir(parents=True, exist_ok=True)
    (directory/(stamp+'_PROJEKTOR_METADATOS.md')).write_text(
        '# Metadatos de Projektor\n\n'+message+'\n\nRespaldo: '+str(backup)+'\nNo se modificaron medios, progreso, preferencias de reproducción ni Jellyfin.\n')

def save_provider_config():
    data = json.load(sys.stdin)
    token = str(data.get('token', '')).strip()
    if not token:
        token = provider_config().get('token', '')
    if not token or len(token) > 4096 or not re.fullmatch(r'[A-Za-z0-9_.-]+', token):
        raise ValueError('Ingresá una clave API o token de lectura válido de TMDB')
    audit = audit_backup(config=True)
    path = provider_config_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temp = tempfile.mkstemp(dir=path.parent, prefix='.metadata-')
    try:
        with os.fdopen(fd, 'w') as handle:
            json.dump({'token': token}, handle)
        os.replace(temp, path)
    finally:
        if os.path.exists(temp): os.unlink(temp)
    audit_finish(audit, 'Credencial de TMDB guardada localmente con permisos 0600. No se incluye en este registro.')
    return {'message': 'Clave guardada. Usá «Probar conexión» para verificarla.'}

def metadata_language():
    path = Path(os.environ.get('XDG_CONFIG_HOME', str(Path.home()/'.config'))) / 'projektor/settings.json'
    try: choice = json.loads(path.read_text()).get('interface_language', 0)
    except (OSError, ValueError): choice = 0
    if choice in (1, 2, 3): return {1:'es-ES', 2:'en-US', 3:'pt-BR'}[choice]
    locale = next((os.environ[k] for k in ('LC_ALL','LC_MESSAGES','LANG') if os.environ.get(k)), '').lower().replace('-', '_')
    if locale == 'es' or locale.startswith('es_'): return 'es-ES'
    if locale.startswith('pt_br'): return 'pt-BR'
    return 'en-US'

def api(endpoint, params=None, language=None):
    token = provider_config().get('token', '')
    if not token:
        raise ValueError('Configurá la clave de TMDB en Configuración → Bibliotecas → Metadatos en Internet.')
    params = dict(params or {})
    params['language'] = language or metadata_language()
    headers = {'Accept': 'application/json', 'User-Agent': 'Projektor/0.1'}
    if re.fullmatch(r'[a-fA-F0-9]{32}', token):
        params['api_key'] = token
    else:
        headers['Authorization'] = 'Bearer '+token
    request = urllib.request.Request('https://api.themoviedb.org/3/'+endpoint+'?'+urllib.parse.urlencode(params), headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            raw = response.read(4_000_001)
        if len(raw) > 4_000_000: raise ValueError('Respuesta de TMDB demasiado grande')
        return json.loads(raw)
    except urllib.error.HTTPError as error:
        messages = {401: 'La clave de TMDB no es válida.', 403: 'TMDB rechazó el acceso.', 404: 'El título no existe en TMDB.', 429: 'TMDB pidió esperar. Intentá nuevamente en unos segundos.'}
        raise ValueError(messages.get(error.code, 'TMDB no está disponible. Intentá más tarde.')) from None
    except (urllib.error.URLError, TimeoutError, OSError, json.JSONDecodeError):
        raise ValueError('No se pudo conectar con TMDB. Revisá tu conexión e intentá nuevamente.') from None

def download_art(remote, size):
    if not remote: return ''
    if size not in ('w185', 'w500', 'w1280') or not re.fullmatch(r'/[A-Za-z0-9_-]+\.(jpg|png|webp)', remote):
        raise ValueError('TMDB devolvió una ruta de imagen inválida')
    directory = Path(os.environ.get('XDG_DATA_HOME', str(Path.home()/'.local/share')))/'projektor/artwork/tmdb'
    directory.mkdir(parents=True, exist_ok=True)
    target = directory/(size+'_'+remote[1:])
    if target.is_file(): return str(target)
    request = urllib.request.Request('https://image.tmdb.org/t/p/'+size+remote, headers={'User-Agent':'Projektor/0.1'})
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            if not response.headers.get_content_type().startswith('image/'):
                raise ValueError('La respuesta no es una imagen')
            data = response.read(8_000_001)
        if len(data) > 8_000_000 or not data: raise ValueError('Imagen inválida o demasiado grande')
    except (urllib.error.URLError, TimeoutError, OSError):
        raise ValueError('No se pudo descargar la carátula. Intentá nuevamente.') from None
    fd, temp = tempfile.mkstemp(dir=directory, prefix='.download-')
    try:
        with os.fdopen(fd, 'wb') as handle: handle.write(data)
        os.replace(temp, target)
    finally:
        if os.path.exists(temp): os.unlink(temp)
    return str(target)

def credit_people(db, credits, portraits=True):
    from concurrent.futures import ThreadPoolExecutor
    # Reutiliza retratos ya importados cuando el nombre tiene una única imagen local.
    known = {}
    for row in db.execute('SELECT data FROM metadata_overrides'):
        for person in json.loads(row['data']).get('People', []):
            image = person.get('LocalPoster', '')
            if image and Path(image).is_file():
                known.setdefault(person.get('Name',''), set()).add(image)
    def actor(person):
        result = {'Name': person['name'], 'Role': person.get('character'), 'Type':'Actor',
                  'TmdbId': person.get('id'), 'ProfilePath': person.get('profile_path') or ''}
        cached = known.get(person['name'], set())
        if len(cached) == 1:
            result['LocalPoster'] = next(iter(cached))
        elif portraits and person.get('profile_path'):
            try: result['LocalPoster'] = download_art(person['profile_path'], 'w185')
            except ValueError: pass
        return result
    with ThreadPoolExecutor(max_workers=4) as pool:
        people = list(pool.map(actor, [p for p in credits.get('cast', []) if p.get('name')]))
    people += [{'Name':p['name'], 'Type':'Director' if p.get('job')=='Director' else 'Writer',
                'TmdbId':p.get('id'), 'ProfilePath':p.get('profile_path') or ''}
               for p in credits.get('crew', []) if p.get('name') and p.get('job') in ('Director','Writer','Screenplay')]
    return people

def person_movies(db, name, identifier, role='Actor'):
    result=[];wanted=normalized_title(name)
    for item in query(db)['items']:
        if item.get('Type') not in ('Movie','Series') or item.get('MediaCategory')=='MusicVideo':continue
        for person in item.get('People',[]):
            if person.get('Type')!=role:continue
            known=person.get('TmdbId')
            match=str(known)==str(identifier) if known and identifier else normalized_title(person.get('Name',''))==wanted
            if match:result.append(item);break
    return sorted(result,key=lambda i:(-(i.get('ProductionYear') or 0),i.get('Name','')))

def person_details(db, name, identifier='', portrait='', role='Actor'):
    if role not in ('Actor','Director'):raise ValueError('Tipo de ficha no válido.')
    directory=Path(os.environ.get('XDG_DATA_HOME',str(Path.home()/'.local/share')))/'projektor/people'
    directory.mkdir(parents=True,exist_ok=True)
    identifier=int(identifier) if str(identifier).isdigit() and int(identifier)>0 else None
    requested = metadata_language()
    profile={'Name':name,'LocalPoster':portrait,'Biography':'','BiographyLanguage':requested,'TmdbId':identifier}
    warning='';cached=None
    if not identifier:
        matches=[]
        for path in directory.glob('*.json'):
            try:
                data=json.loads(path.read_text())
                if normalized_title(data.get('Name',''))==normalized_title(name):matches.append(data)
            except (OSError,ValueError):continue
        identifiers={p['TmdbId'] for p in matches}
        if len(identifiers)==1:identifier=next(iter(identifiers))
    if identifier:
        try:cached=json.loads((directory/(str(identifier)+'-'+requested+'.json')).read_text())
        except (OSError,ValueError):pass
    try:
        if cached and time.time()-cached.get('FetchedAt',0)<30*86400:
            profile=cached
        else:
            if not identifier and role == 'Director':
                # Usa los créditos de una película conocida para distinguir homónimos.
                for movie in person_movies(db,name,None,role):
                    if movie.get('Type') != 'Movie': continue
                    movie_id=(movie.get('ProviderIds') or {}).get('Tmdb')
                    if not movie_id or not str(movie_id).isdigit():continue
                    credits=api('movie/'+str(movie_id)+'/credits')
                    candidates={p['id'] for p in credits.get('crew',[]) if p.get('job')=='Director' and normalized_title(p.get('name',''))==normalized_title(name)}
                    if len(candidates)==1:
                        identifier=next(iter(candidates));break
            if not identifier:
                matches={p['id']:p for p in api('search/person',{'query':name,'include_adult':'false'}).get('results',[]) if normalized_title(p.get('name',''))==normalized_title(name)}
                if len(matches)!=1:raise ValueError('No hay una identificación inequívoca para la biografía de esta persona.')
                identifier=next(iter(matches))
            data=api('person/'+str(identifier),language=requested);bio=data.get('biography') or '';language=requested
            if not bio and requested != 'en-US':
                try:bio=api('person/'+str(identifier),language='en-US').get('biography') or '';language='en'
                except ValueError:pass
            profile={'Name':data.get('name') or name,'Biography':bio,'BiographyLanguage':language,
                     'Birthday':data.get('birthday') or '', 'Deathday':data.get('deathday') or '',
                     'PlaceOfBirth':data.get('place_of_birth') or '', 'TmdbId':identifier,'LocalPoster':portrait,'FetchedAt':time.time()}
            if not portrait and data.get('profile_path'):
                try:profile['LocalPoster']=download_art(data['profile_path'],'w500')
                except ValueError:pass
            fd,temp=tempfile.mkstemp(dir=directory,prefix='.person-')
            try:
                with os.fdopen(fd,'w') as f:json.dump(profile,f,ensure_ascii=False)
                os.replace(temp,directory/(str(identifier)+'-'+requested+'.json'))
            finally:
                if os.path.exists(temp):os.unlink(temp)
    except (ValueError,OSError) as error:
        warning=str(error) if isinstance(error,ValueError) else 'No se pudo obtener la biografía.'
        if cached:profile=cached
    return {'person':profile,'items':person_movies(db,name,identifier,role),'warning':warning}

def media_row(db, media_id):
    row = db.execute('SELECT * FROM media WHERE id=?', (media_id,)).fetchone()
    if row is None: raise ValueError('El título ya no pertenece a la biblioteca. Actualizá el catálogo.')
    if row['kind'] not in ('Movie','Series'): raise ValueError('Identificá la serie desde su ficha.')
    return row

def media_type(row):
    return 'movie' if row['kind'] == 'Movie' else 'tv'

def summary(result, kind):
    date = result.get('release_date' if kind == 'movie' else 'first_air_date') or ''
    return {
        'id': result['id'],
        'name': result.get('title' if kind == 'movie' else 'name') or 'Sin título',
        'original': result.get('original_title' if kind == 'movie' else 'original_name') or '',
        'year': date[:4], 'overview': result.get('overview') or '',
        'poster': result.get('poster_path') or '',
        'url': 'https://www.themoviedb.org/'+kind+'/'+str(result['id'])
    }

def saga_movies(db):
    movies = {}
    for row in db.execute("SELECT m.path,m.data,o.data AS override FROM media m LEFT JOIN metadata_overrides o ON o.path=m.path JOIN folders f ON f.id=m.folder_id WHERE m.kind='Movie' AND f.category!='musicvideos'"):
        item = json.loads(row['data'])
        if row['override']: item.update(json.loads(row['override']))
        identifier = str((item.get('ProviderIds') or {}).get('Tmdb') or '')
        if identifier.isdigit(): movies[row['path']] = identifier
    return movies


def sync_movie_saga(db, movie_id, result=None):
    movie_id = str(movie_id)
    now = int(time.time())
    cached = db.execute('SELECT data FROM saga_checks WHERE movie_id=?', (movie_id,)).fetchone()
    if result is not None:
        collection = result.get('belongs_to_collection')
    elif cached and cached['data'] is not None:
        collection = json.loads(cached['data'])
    else:
        result = api('movie/'+movie_id)
        if str(result.get('id')) != movie_id or 'belongs_to_collection' not in result:
            raise ValueError('TMDB devolvió una película incompleta')
        collection = result['belongs_to_collection']
    movies = saga_movies(db)
    own_paths = {p for p, identifier in movies.items() if identifier == movie_id}
    collection_id = str((collection or {}).get('id') or '')
    if collection is not None and not collection_id.isdigit():
        raise ValueError('TMDB devolvió una saga inválida')
    saved = [(r['id'], json.loads(r['data'])) for r in db.execute('SELECT id,data FROM collections')]
    found = next(((key, item) for key, item in saved if str((item.get('ProviderIds') or {}).get('Tmdb')) == collection_id), None) if collection else None
    info = None
    if collection:
        if found and found[1].get('TmdbParts') and found[1].get('MetadataLanguage') == metadata_language():
            info = found[1]
        else:
            details = api('collection/'+collection_id)
            if str(details.get('id')) != collection_id or not isinstance(details.get('parts'), list):
                raise ValueError('TMDB devolvió una saga incompleta')
            english = details if metadata_language() == 'en-US' else api('collection/'+collection_id, language='en-US')
            parts = sorted(details['parts'], key=lambda p: (p.get('release_date') or '9999', p['id']))
            if not parts or int(movie_id) not in [p['id'] for p in parts]:
                raise ValueError('La película no figura entre las entregas de la saga')
            info = {'Name': details.get('name') or english.get('name') or collection.get('name'),
                    'EnglishTitle': english.get('name') or details.get('name'),
                    'Overview': details.get('overview') or english.get('overview') or '',
                    'Type': 'BoxSet', 'ProviderIds': {'Tmdb': collection_id},
                    'MetadataLanguage': metadata_language(), 'MetadataProvider': 'TMDB',
                    'MetadataUrl': 'https://www.themoviedb.org/collection/'+collection_id,
                    'TmdbParts': [{'id': p['id'], 'release_date': p.get('release_date', '')} for p in parts]}
            part_ids = {str(p['id']) for p in parts}
            # Identifica sagas importadas por sus integrantes, sin unir listas temáticas.
            if not found:
                candidates = []
                for key, item in saved:
                    if item.get('MediaCategory') == 'MusicVideo' or (item.get('ProviderIds') or {}).get('Tmdb'): continue
                    members = {r[0] for r in db.execute('SELECT path FROM collection_members WHERE collection_id=?', (key,))}
                    known = {movies[p] for p in members if p in movies}
                    names = {normalized_title(v or '') for v in (info['Name'], info['EnglishTitle'])}
                    if members and ((known & part_ids and normalized_title(item.get('Name','')) in names) or (members <= movies.keys() and known <= part_ids and len(known) >= 2)):
                        candidates.append((len(known), key, item))
                if candidates:
                    _, key, item = max(candidates, key=lambda entry: (entry[0], entry[1]))
                    found = key, item
            old = found[1] if found else {}
            for field, remote, size in [('LocalPoster', details.get('poster_path') or english.get('poster_path'), 'w500'), ('LocalBackdrop', details.get('backdrop_path') or english.get('backdrop_path'), 'w1280')]:
                if old.get(field) and Path(old[field]).is_file(): info[field] = old[field]
                elif remote: info[field] = download_art(remote, size)
            if found: info = {**old, **info}
    key = found[0] if found else 'tmdb-collection-'+collection_id
    with db:
        # Solo retira vínculos creados automáticamente si se corrigió la identificación.
        for path in own_paths:
            old = db.execute('SELECT collection_id FROM saga_links WHERE path=?', (path,)).fetchone()
            if old and (not collection or old[0] != key):
                db.execute('DELETE FROM collection_members WHERE collection_id=? AND path=?', (old[0], path))
                db.execute('DELETE FROM saga_links WHERE path=?', (path,))
        if collection:
            info['Id'] = key
            db.execute('INSERT INTO collections VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name,data=excluded.data', (key, info['Name'], json.dumps(info, ensure_ascii=False)))
            positions = {str(p['id']): index for index, p in enumerate(info['TmdbParts'])}
            for path, identifier in movies.items():
                if identifier not in positions: continue
                exists = db.execute('SELECT 1 FROM collection_members WHERE collection_id=? AND path=?', (key,path)).fetchone()
                db.execute('INSERT INTO collection_members VALUES(?,?,?) ON CONFLICT(collection_id,path) DO UPDATE SET position=excluded.position', (key,path,positions[identifier]))
                if not exists:
                    db.execute('INSERT INTO saga_links VALUES(?,?) ON CONFLICT(path) DO UPDATE SET collection_id=excluded.collection_id', (path,key))
            extras = [r[0] for r in db.execute('SELECT path FROM collection_members WHERE collection_id=? ORDER BY position,path', (key,)) if movies.get(r[0]) not in positions]
            for offset, path in enumerate(extras, len(positions)):
                db.execute('UPDATE collection_members SET position=? WHERE collection_id=? AND path=?', (offset,key,path))
            # La respuesta de la colección también confirma la pertenencia de sus entregas.
            for part in info['TmdbParts']:
                db.execute('INSERT INTO saga_checks VALUES(?,?,?,0) ON CONFLICT(movie_id) DO UPDATE SET data=excluded.data,updated=excluded.updated,retry=0', (str(part['id']),json.dumps(collection),now))
        db.execute('INSERT INTO saga_checks VALUES(?,?,?,0) ON CONFLICT(movie_id) DO UPDATE SET data=excluded.data,updated=excluded.updated,retry=0', (movie_id,json.dumps(collection),now))
    return key if collection else None


def complete_sagas(db, limit=2):
    if not provider_config().get('token'): return {'checked':0,'errors':0}
    movies = saga_movies(db)
    checks = {r['movie_id']: r for r in db.execute('SELECT * FROM saga_checks')}
    memberships = {}
    for row in db.execute('SELECT cm.path,c.data FROM collection_members cm JOIN collections c ON c.id=cm.collection_id'):
        memberships.setdefault(row['path'], set()).add(str((json.loads(row['data']).get('ProviderIds') or {}).get('Tmdb')))
    pending = set()
    for path, identifier in movies.items():
        check = checks.get(identifier)
        if check and check['retry'] > int(time.time()): continue
        if not check or check['data'] is None:
            pending.add(identifier)
        else:
            collection = json.loads(check['data'])
            if collection and str(collection['id']) not in memberships.get(path, set()): pending.add(identifier)
    pending = sorted(pending, key=int)[:limit]
    if not pending: return {'checked':0,'errors':0}
    audit = audit_backup(db)
    errors = 0
    for identifier in pending:
        try: sync_movie_saga(db, identifier)
        except (ValueError, OSError):
            errors += 1
            with db:
                db.execute('INSERT INTO saga_checks VALUES(?,NULL,0,?) ON CONFLICT(movie_id) DO UPDATE SET retry=excluded.retry', (identifier,int(time.time())+3600))
    audit_finish(audit, f'Sagas automáticas: {len(pending)} películas revisadas; {errors} pendientes de reintento.')
    return {'checked':len(pending),'errors':errors}


def metadata_command(db, mode, args):
    if mode == 'metadata-complete-sagas': return complete_sagas(db, int(args[0]) if args else 2)
    if mode.startswith('metadata-ratings-'): return ratings_command(db, mode)
    if mode == 'metadata-person': return person_details(db,*args)
    if mode == 'metadata-config':
        return {'configured': bool(provider_config().get('token'))}
    if mode == 'metadata-save-config': return save_provider_config()
    if mode == 'metadata-test':
        api('configuration')
        return {'message': 'Conexión con TMDB verificada.'}
    row = media_row(db, args[0])
    kind = media_type(row)
    if mode == 'metadata-search':
        text = args[1].strip()
        year = args[2].strip() if len(args)>2 else ''
        if not text: raise ValueError('Escribí un título para buscar.')
        params = {'query': text, 'include_adult':'false'}
        if year:
            if not re.fullmatch(r'\d{4}',year): raise ValueError('El año debe tener cuatro cifras, o quedar vacío.')
            params['primary_release_year' if kind == 'movie' else 'first_air_date_year'] = year
        results = api('search/'+kind, params).get('results', [])
        return {'results': [summary(r,kind) for r in results[:20]]}
    if mode == 'metadata-preview':
        return {'path': download_art(args[1], 'w185')}
    if mode == 'metadata-reset':
        audit = audit_backup(db)
        db.execute('DELETE FROM metadata_overrides WHERE path=?',(row['path'],)); db.commit()
        audit_finish(audit, 'Restaurados los metadatos locales de '+row['name']+'.')
        return {'message': 'Se restauraron los metadatos locales.', 'items':query(db)['items']}
    if mode == 'metadata-apply':
        identifier = int(args[1])
        if identifier <= 0: raise ValueError('Identificador de TMDB inválido')
        requested = metadata_language()
        result = api(kind+'/'+str(identifier), {'append_to_response':'credits'}, language=requested)
        if result.get('id') != identifier: raise ValueError('Respuesta de identificación inválida')
        english_data = result if requested == 'en-US' else {}
        if requested != 'en-US':
            try: english_data = api(kind+'/'+str(identifier), language='en-US')
            except ValueError: pass
        english = english_data.get('title' if kind=='movie' else 'name') or ''
        overview_language = requested if result.get('overview') else 'en-US'
        # Conserva cada campo traducido; solo completa los vacíos con inglés.
        for field in ('title','name','overview','tagline','poster_path','backdrop_path'):
            if not result.get(field) and english_data.get(field): result[field] = english_data[field]
        info = summary(result, kind)
        patch = {'Genres': [g['name'] for g in result.get('genres', []) if g.get('name')], 'Name': info['name'], 'EnglishTitle':english, 'OriginalTitle': info['original'], 'Overview': info['overview'],
                 'ProductionYear': int(info['year']) if info['year'].isdigit() else None,
                 'CommunityRating': result.get('vote_average'), 'TmdbRating': result.get('vote_average'),
                 'MetadataLanguage':requested, 'OverviewLanguage':overview_language, 'MetadataProvider':'TMDB', 'MetadataUrl':info['url'], 'MetadataId':str(identifier)}
        previous = db.execute('SELECT data FROM metadata_overrides WHERE path=?', (row['path'],)).fetchone()
        previous_data = json.loads(previous['data']) if previous else json.loads(row['data'])
        if previous_data.get('AddedAt'): patch['AddedAt'] = previous_data['AddedAt']
        patch['Taglines'] = [result['tagline']] if result.get('tagline') else []
        patch['Studios'] = [{'Name': s['name']} for s in result.get('production_companies', []) if s.get('name')]
        credits = result.get('credits', {})
        if kind == 'tv':
            credits = api('tv/'+str(identifier)+'/aggregate_credits', language=requested)
            credits = {
                'cast': [{**p, 'character': ' / '.join(dict.fromkeys(r.get('character','') for r in p.get('roles',[]) if r.get('character')))} for p in credits.get('cast',[])],
                'crew': [{**p, 'job': job.get('job')} for p in credits.get('crew',[]) for job in p.get('jobs',[])],
            }
        patch['People'] = credit_people(db, credits, portraits=kind != 'tv')
        patch['ProviderIds'] = {'Tmdb': str(identifier)}
        if result.get('imdb_id'): patch['ProviderIds']['Imdb'] = result['imdb_id']
        # Nunca se sustituye una imagen local por vacío si el proveedor no tiene arte.
        for field, remote, size in [('LocalPoster', result.get('poster_path'), 'w500'), ('LocalBackdrop',result.get('backdrop_path'),'w1280')]:
            if remote: patch[field] = download_art(remote,size)
        audit = audit_backup(db)
        with db:
            if len(args)>2 and args[2]=='automatic' and db.execute('SELECT 1 FROM metadata_overrides WHERE path=?',(row['path'],)).fetchone():
                return {'message':'Identificación existente conservada.'}
            media_row(db,args[0])
            db.execute('INSERT INTO metadata_overrides(path,provider,provider_id,data,updated) VALUES(?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET provider=excluded.provider,provider_id=excluded.provider_id,data=excluded.data,updated=excluded.updated',
                       (row['path'],'TMDB',str(identifier),json.dumps(patch,ensure_ascii=False),int(time.time())))
        if kind == 'movie':
            try: sync_movie_saga(db, identifier, result)
            except (ValueError, OSError): pass  # El escáner reintenta la saga sin perder los metadatos.
        audit_finish(audit, ('Identificación automática: ' if len(args)>2 and args[2]=='automatic' else 'Identificación manual: ')+row['name']+' → '+info['name']+' ('+info['year']+'), TMDB '+str(identifier)+'.')
        try: refresh_ratings(db, row['path'], patch)
        except ValueError: pass
        return {'message': 'Identificación y carátulas guardadas.', 'items':query(db)['items']}
    raise ValueError('Operación de metadatos desconocida')

# Las valoraciones se conservan separadas del proveedor de sinopsis y carátulas.
def ratings_config_path():
    return provider_config_path().with_name('ratings.json')

def ratings_key():
    try: return json.loads(ratings_config_path().read_text()).get('token', '')
    except (OSError, ValueError): return ''

def omdb(identifier):
    if not re.fullmatch(r'tt\d{7,10}', identifier): raise ValueError('IMDb ID inválido')
    key = ratings_key()
    if not key: raise ValueError('Configurá una clave de OMDb para descargar calificaciones adicionales.')
    url = 'https://www.omdbapi.com/?' + urllib.parse.urlencode({'apikey':key,'i':identifier})
    try:
        with urllib.request.urlopen(url, timeout=15) as response: data = json.loads(response.read(1_000_001))
    except (OSError, ValueError): raise ValueError('No se pudo consultar OMDb. Revisá la clave, la conexión o el límite diario.') from None
    if data.get('Response') != 'True':
        if data.get('Error') == 'Movie not found!': return {}
        raise ValueError('No se pudo consultar OMDb. Revisá la clave, la conexión o el límite diario.')
    if data.get('imdbID') != identifier: raise ValueError('IMDb ID inválido')
    result = {}
    for entry in data.get('Ratings', []):
        source, value = entry.get('Source'), str(entry.get('Value',''))
        if source == 'Internet Movie Database' and re.fullmatch(r'\d+(\.\d+)?/10', value):
            number = float(value[:-3])
            if 0 <= number <= 10: result['IMDb'] = number
        elif source == 'Rotten Tomatoes' and re.fullmatch(r'\d+%', value):
            number = int(value[:-1])
            if 0 <= number <= 100: result['Rotten Tomatoes'] = number
    return result

def refresh_ratings(db, path, item):
    identifier = (item.get('ProviderIds') or {}).get('Imdb','')
    if not re.fullmatch(r'tt\d{7,10}', identifier) or not ratings_key(): return False
    cached = db.execute('SELECT * FROM ratings_cache WHERE path=?',(path,)).fetchone()
    if cached and cached['imdb_id'] == identifier and cached['updated'] > time.time()-30*86400: return False
    result = omdb(identifier)
    previous = json.loads(cached['data']) if cached and cached['imdb_id']==identifier else {}
    previous.update(result)
    with db:
        db.execute('INSERT OR REPLACE INTO ratings_cache VALUES(?,?,?,?)',(path,identifier,json.dumps(previous),int(time.time())))
    return True

def ratings_command(db, mode):
    if mode == 'metadata-ratings-config': return {'configured':bool(ratings_key())}
    if mode == 'metadata-ratings-save':
        key = str(json.load(sys.stdin).get('token','')).strip() or ratings_key()
        if not re.fullmatch(r'[A-Za-z0-9]{4,128}',key): raise ValueError('Ingresá una clave de OMDb válida.')
        path=ratings_config_path(); path.parent.mkdir(parents=True,exist_ok=True)
        audit=audit_backup()
        if path.exists(): shutil.copy2(path,audit[2]/'ratings.json')
        fd,temp=tempfile.mkstemp(dir=path.parent,prefix='.ratings-')
        try:
            with os.fdopen(fd,'w') as stream: json.dump({'token':key},stream)
            os.replace(temp,path)
        finally:
            if os.path.exists(temp): os.unlink(temp)
        audit_finish(audit,'Clave de OMDb guardada localmente con permisos 0600.')
        return {'message':'Clave guardada. Usá «Probar conexión» para verificarla.'}
    if mode == 'metadata-ratings-test':
        omdb('tt0088763')
        return {'message':'Conexión con OMDb verificada.'}
    if mode == 'metadata-ratings-refresh':
        if not ratings_key(): raise ValueError('Configurá una clave de OMDb para descargar calificaciones adicionales.')
        audit=audit_backup(db)
        count=0
        for row in db.execute("SELECT * FROM media WHERE kind IN ('Movie','Series')").fetchall():
            item=json.loads(row['data'])
            override=db.execute('SELECT data FROM metadata_overrides WHERE path=?',(row['path'],)).fetchone()
            if override:item.update(json.loads(override['data']))
            try: count += refresh_ratings(db,row['path'],item)
            except ValueError:
                audit_finish(audit,'Consulta de OMDb interrumpida; se conservaron las calificaciones ya obtenidas.')
                raise
            if count >= 100: break
        audit_finish(audit,'Calificaciones adicionales consultadas: '+str(count)+'.')
        return {'message':'Calificaciones actualizadas. Cada tanda consulta hasta 100 títulos; los datos recientes se reutilizan.'}
    raise ValueError('Operación de metadatos desconocida')
