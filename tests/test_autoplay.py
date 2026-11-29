import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class AutoplayTests(unittest.TestCase):
    def test_episode_order_season_change_and_unavailable_files(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'XDG_DATA_HOME': temp, 'XDG_CONFIG_HOME': temp,
        }):
            scope = {'__name__': 'tested'}
            exec('\n'.join((ROOT/'resources'/name).read_text() for name in
                          ['metadata.py', 'automation.py', 'local_catalog.py']), scope)
            db = scope['connect']()
            db.execute("INSERT INTO folders(id,path,kind) VALUES(1,?,'series')", (temp,))
            paths = {}
            for name, series, season, episode, available in [
                ('first', 'A', 1, 1, 1), ('second', 'A', 1, 2, 1),
                ('season2', 'A', 2, 1, 1), ('other', 'B', 1, 3, 1),
                ('offline', 'A', 1, 3, 0), ('missing', 'A', 1, 4, 1),
            ]:
                path = str(Path(temp)/(name+'.mp4'))
                paths[name] = path
                if name != 'missing': Path(path).touch()
                item = {'Id': name, 'Name': name, 'Type': 'Episode', 'Path': path}
                db.execute('INSERT INTO media(id,folder_id,path,parent_id,kind,name,season,episode,available,data) VALUES(?,1,?,?,\'Episode\',?,?,?,?,?)',
                           (name,path,series,name,season,episode,available,json.dumps(item)))
            db.commit()
            following = scope['next_episode']
            self.assertEqual(following(db, paths['first'])['Id'], 'second')
            self.assertEqual(following(db, paths['second'])['Id'], 'season2')
            self.assertIsNone(following(db, paths['season2']))
            self.assertIsNone(following(db, '/not-in-library.mp4'))
            db.execute("UPDATE media SET kind='Movie' WHERE id='first'")
            self.assertIsNone(following(db, paths['first']))


if __name__ == '__main__':
    unittest.main()
