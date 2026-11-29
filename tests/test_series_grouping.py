import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]

class SeriesGroupingTests(unittest.TestCase):
    def test_same_identity_groups_seasons_without_merging_namesakes(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'XDG_DATA_HOME': temp, 'XDG_CONFIG_HOME': temp}):
            scope = {'__name__': 'tested'}
            exec('\n'.join((ROOT/'resources'/n).read_text() for n in ['metadata.py', 'automation.py', 'local_catalog.py']), scope)
            db = scope['connect']()
            db.execute("INSERT INTO folders(id,path,kind) VALUES(1,?,'series')", (temp,))
            for identifier, tmdb in [('a', '66732'), ('b', '66732'), ('c', 'other')]:
                item = {'Id': identifier, 'Type': 'Series', 'Path': temp+'/'+identifier, 'Name': 'Same name', 'ProviderIds': {'Tmdb': tmdb}}
                scope['put'](db, 1, item)
            paths = []
            for season, parent in [(1, 'a'), (2, 'b')]:
                path = temp+'/'+parent+'.mp4'
                Path(path).touch()
                paths.append(path)
                item = {'Id': parent+'ep', 'Type': 'Episode', 'Path': path, 'Name': 'Episode', 'ParentIndexNumber': season, 'IndexNumber': 1}
                scope['put'](db, 1, item, parent, season, 1)
            self.assertEqual(len([i for i in scope['query'](db)['items'] if i['Type']=='Series']), 2)
            self.assertEqual(len(scope['query'](db, 'a')['items']), 2)
            self.assertEqual(len(scope['query'](db, 'b')['items']), 2)
            self.assertEqual(scope['next_episode'](db, paths[0])['Path'], paths[1])
            self.assertEqual(scope['playback_navigation'](db, paths[1])['previous']['Path'], paths[0])
            self.assertEqual(db.execute("SELECT count(*) FROM media WHERE kind='Series'").fetchone()[0], 3)
            db.close()
