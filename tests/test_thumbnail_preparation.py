import json
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]

class ThumbnailPreparationTests(unittest.TestCase):
    def test_new_images_cached_once_remote_urls_ignored_and_errors_retried(self):
        scope = {'__name__': 'tested'}
        exec('\n'.join((ROOT/'resources'/name).read_text() for name in
                       ['metadata.py', 'automation.py', 'local_catalog.py']), scope)
        db = sqlite3.connect(':memory:')
        for table in ('media', 'collections', 'metadata_overrides'):
            db.execute('CREATE TABLE '+table+' (data TEXT)')
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'XDG_CACHE_HOME':temp, 'PROJEKTOR_EXECUTABLE':'/usr/bin/true'
        }):
            def add(path):
                db.execute('INSERT INTO media VALUES(?)', (json.dumps({'LocalPoster':path}),))
            add('/media/test/first.jpg'); add('/tmdb-relative.jpg')
            batches = []
            def worker(args, **kwargs):
                paths = json.loads(Path(args[2]).read_text()); batches.append(paths)
                return type('Result', (), {'stdout':json.dumps({'total':len(paths), 'failed':[p for p in paths if 'bad' in p]})})()
            with patch.object(scope['subprocess'], 'run', side_effect=worker):
                prepare = scope['prepare_catalog_thumbnails']
                prepare(db); prepare(db)
                self.assertEqual(batches, [['/media/test/first.jpg']])
                add('/media/test/new.jpg'); add('/media/test/bad.jpg')
                prepare(db); prepare(db)
                self.assertEqual(len(batches), 2)
                self.assertEqual(batches[1], ['/media/test/bad.jpg','/media/test/new.jpg'])
                with patch.object(scope['time'], 'time', return_value=scope['time'].time()+3601):
                    prepare(db)
                self.assertEqual(batches[-1], ['/media/test/bad.jpg'])
                self.assertFalse(list(Path(temp).rglob('.pending-*')))

if __name__ == '__main__':
    unittest.main()
