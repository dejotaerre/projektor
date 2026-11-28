import io
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT=Path(__file__).resolve().parents[1]
SOURCE='\n'.join((ROOT/'resources'/name).read_text() for name in ('metadata.py','automation.py','local_catalog.py'))

class SubtitleTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path=Path(self.temp.name)/'Movie.mkv'
        self.path.write_bytes(b'original video')
        self.db=sqlite3.connect(':memory:')
        self.db.row_factory=sqlite3.Row
        self.db.execute('CREATE TABLE media (id TEXT, path TEXT, kind TEXT)')
        self.db.execute('INSERT INTO media VALUES (?,?,?)',('movie',str(self.path),'Movie'))
        self.addCleanup(self.db.close)
        self.scope={'__name__':'test'}
        exec(SOURCE,self.scope)
        self.scope['subtitle_inventory']=lambda path: []
        self.api=Mock()
        self.scope['subtitle_api']=self.api

    def test_search_keeps_file_ids_and_alternatives_with_existing_subtitles(self):
        self.path.with_suffix('.srt').write_text('existing subtitle')
        self.api.return_value={'total_pages':2,'data':[{'attributes':{
            'release':'BluRay version','language':'es','hearing_impaired':True,
            'files':[{'file_id':42},{'file_id':43}], 'feature_details':{'title':'Movie','year':2020}
        }}]}
        result=self.scope['manual_subtitles']('subtitles-search',['movie','es','Movie','2'],self.db)
        self.assertEqual([r['file_id'] for r in result['results']],[42,43])
        self.assertEqual(result['total_pages'],2)
        self.assertEqual(self.api.call_args.args[1]['page'],2)

    def test_download_adds_alternative_and_never_overwrites_existing_files(self):
        existing=self.path.with_suffix('.srt')
        existing.write_text('original subtitle')
        target=self.path.with_name('Movie.es.os-42.srt')
        self.api.return_value={'link':'https://dl.opensubtitles.com/test'}
        with patch('urllib.request.urlopen',return_value=io.BytesIO(b'1\n00:00:01,000 --> 00:00:02,000\nHello\n')):
            self.scope['manual_subtitles']('subtitles-download',['movie','es','42'],self.db)
        self.assertTrue(target.is_file())
        self.assertEqual(existing.read_text(),'original subtitle')
        self.assertEqual(self.path.read_bytes(),b'original video')
        self.api.reset_mock()
        with self.assertRaises(ValueError):
            self.scope['manual_subtitles']('subtitles-download',['movie','es','42'],self.db)
        self.api.assert_not_called()
        self.assertFalse(list(self.path.parent.glob('.projektor-sub-*')))

    def test_invalid_language_and_external_download_host_are_rejected(self):
        with self.assertRaises(ValueError):
            self.scope['manual_subtitles']('subtitles-search',['movie','../../x','Movie'],self.db)
        self.api.return_value={'link':'https://example.com/subtitle'}
        with self.assertRaises(ValueError):
            self.scope['manual_subtitles']('subtitles-download',['movie','en','42'],self.db)
        self.assertEqual(list(self.path.parent.iterdir()),[self.path])

    def test_existing_alternative_symlink_is_not_followed(self):
        other=self.path.parent/'keep.txt'
        other.write_text('preserve')
        self.path.with_name('Movie.en.os-1.srt').symlink_to(other)
        with self.assertRaises(ValueError):
            self.scope['manual_subtitles']('subtitles-download',['movie','en','1'],self.db)
        self.api.assert_not_called()
        self.assertEqual(other.read_text(),'preserve')

if __name__=='__main__':
    unittest.main()
