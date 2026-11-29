import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class SagaTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.env = patch.dict(os.environ, {'XDG_DATA_HOME': self.temp.name, 'XDG_CONFIG_HOME': self.temp.name})
        self.env.start()
        self.addCleanup(self.env.stop)
        self.s = {'__name__': 'tested'}
        exec('\n'.join((ROOT/'resources'/n).read_text() for n in ['metadata.py','automation.py','local_catalog.py']), self.s)
        self.db = self.s['connect']()
        self.addCleanup(self.db.close)
        self.db.execute("INSERT INTO folders(id,path,kind) VALUES(1,?,'movies')", (self.temp.name,))
        self.s['metadata_language'] = lambda: 'en-US'
        self.s['provider_config'] = lambda: {'token':'test'}
        self.s['audit_backup'] = lambda db: None
        self.s['audit_finish'] = lambda *args: None
        self.s['download_art'] = lambda remote,size: '/cached/'+remote.lstrip('/')
        self.calls = []
        self.s['api'] = self.api
        self.details = {'id':9,'name':'Test Collection','poster_path':'/poster.jpg',
                        'parts':[{'id':2,'release_date':'2002-01-01'}, {'id':1,'release_date':'2001-01-01'}, {'id':3,'release_date':'2003-01-01'}]}

    def api(self, endpoint, **kwargs):
        self.calls.append(endpoint)
        if endpoint.startswith('movie/'):
            return {'id':int(endpoint.split('/')[1]),'belongs_to_collection':{'id':9,'name':'Test Collection'}}
        return self.details

    def add(self, identifier):
        path = str(Path(self.temp.name)/f'{identifier}.mp4')
        item = {'Name':str(identifier),'Type':'Movie','Path':path,'ProviderIds':{'Tmdb':str(identifier)}}
        self.db.execute("INSERT INTO media(id,folder_id,path,kind,name,data) VALUES(?,1,?,'Movie',?,?)",(str(identifier),path,str(identifier),json.dumps(item)))
        self.db.commit()
        return path

    def test_create_order_and_later_addition_without_duplicate_or_extra_calls(self):
        self.add(2); self.add(1)
        key = self.s['sync_movie_saga'](self.db, '1')
        self.assertEqual(key, 'tmdb-collection-9')
        self.assertEqual([Path(r[0]).stem for r in self.db.execute('SELECT path FROM collection_members ORDER BY position')], ['1','2'])
        self.calls.clear()
        third = self.add(3)
        self.assertEqual(self.s['complete_sagas'](self.db)['checked'], 1)
        self.assertEqual(self.calls, [])
        self.assertEqual(self.db.execute('SELECT count(*) FROM collections').fetchone()[0], 1)
        self.assertEqual(self.db.execute('SELECT position FROM collection_members WHERE path=?',(third,)).fetchone()[0], 2)
        self.assertEqual(self.s['complete_sagas'](self.db)['checked'], 0)

    def test_reuse_legacy_collection_and_keep_art_and_unrelated_collection(self):
        paths = [self.add(i) for i in [1,2]]
        poster = Path(self.temp.name)/'poster.jpg';poster.touch()
        self.db.execute('INSERT INTO collections VALUES(?,?,?)',('legacy','Old name',json.dumps({'Id':'legacy','Name':'Old name','Type':'BoxSet','LocalPoster':str(poster)})))
        self.db.execute('INSERT INTO collections VALUES(?,?,?)',('personal','Favorites',json.dumps({'Id':'personal','Name':'Favorites','Type':'BoxSet'})))
        for i,p in enumerate(paths): self.db.execute('INSERT INTO collection_members VALUES(?,?,?)',('legacy',p,i))
        self.db.execute('INSERT INTO collection_members VALUES(?,?,0)',('personal',paths[0]));self.db.commit()
        self.assertEqual(self.s['sync_movie_saga'](self.db,'1'),'legacy')
        self.assertEqual(self.db.execute('SELECT count(*) FROM collections').fetchone()[0],2)
        info = json.loads(self.db.execute("SELECT data FROM collections WHERE id='legacy'").fetchone()[0])
        self.assertEqual(info['LocalPoster'],str(poster))
        self.assertEqual(self.db.execute("SELECT count(*) FROM collection_members WHERE collection_id='personal'").fetchone()[0],1)

    def test_legacy_saga_with_bonus_material_is_reused(self):
        paths = [self.add(i) for i in [1,2,99]]
        self.db.execute('INSERT INTO collections VALUES(?,?,?)', ('legacy','Test Collection',json.dumps({'Id':'legacy','Name':'Test Collection','Type':'BoxSet'})))
        for i,path in enumerate(paths): self.db.execute('INSERT INTO collection_members VALUES(?,?,?)',('legacy',path,i))
        self.db.commit()
        self.assertEqual(self.s['sync_movie_saga'](self.db,'1'),'legacy')
        self.assertEqual(self.db.execute('SELECT count(*) FROM collections').fetchone()[0],1)
        members = list(self.db.execute('SELECT path,position FROM collection_members ORDER BY position'))
        self.assertEqual(members[-1]['path'],paths[-1])
        self.assertEqual(members[-1]['position'],3)

    def test_corrected_identity_only_removes_automatic_membership(self):
        path = self.add(1)
        self.s['sync_movie_saga'](self.db,'1')
        self.s['sync_movie_saga'](self.db,'1',{'belongs_to_collection':None})
        self.assertEqual(self.db.execute('SELECT count(*) FROM collection_members WHERE path=?',(path,)).fetchone()[0],0)
        self.assertEqual(self.s['complete_sagas'](self.db)['checked'],0)

    def test_api_failure_retries_without_creating_collection(self):
        self.add(1)
        def fail(*args, **kwargs): raise ValueError('offline')
        self.s['api'] = fail
        self.assertEqual(self.s['complete_sagas'](self.db), {'checked':1,'errors':1})
        self.assertEqual(self.s['complete_sagas'](self.db)['checked'],0)
        self.assertEqual(self.db.execute('SELECT count(*) FROM collections').fetchone()[0],0)


if __name__ == '__main__': unittest.main()
