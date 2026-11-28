import fcntl
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SOURCE = '\n'.join((ROOT/'resources'/name).read_text()
                   for name in ['metadata.py', 'automation.py', 'local_catalog.py'])


class BackgroundTests(unittest.TestCase):
    def test_waits_for_stable_copy_then_imports_without_gui_and_preserves_offline_catalog(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'XDG_DATA_HOME': temp+'/data', 'XDG_CONFIG_HOME': temp+'/config',
            'XDG_STATE_HOME': temp+'/state',
        }):
            scope = {'__name__': 'tested'}
            exec(SOURCE, scope)
            db = scope['connect']()
            folder = Path(temp)/'movies'
            folder.mkdir()
            video = folder/'Example 2020.mkv'
            video.write_bytes(b'copying')
            os.utime(video, (100, 100))
            db.execute("INSERT INTO folders(path,kind,category) VALUES(?,'movies','')", (str(folder),))
            db.commit()
            calls = []
            scope['automatic_metadata'] = lambda db, row: calls.append('metadata') or 'Metadatos y carátulas descargados'
            scope['automatic_subtitle'] = lambda path: calls.append('subtitles') or 'Subtítulo externo conservado'
            scope['historic_metadata'] = lambda: {}
            with patch('subprocess.run', return_value=subprocess.CompletedProcess([], 0, stdout=b'{"format":{"duration":"120"}}')) as probe:
                scope['auto_tick'](db, now=1000)
                self.assertEqual(db.execute('SELECT count(*) FROM media').fetchone()[0], 0)
                video.write_bytes(b'finished-copy')
                os.utime(video, (101, 101))
                scope['auto_tick'](db, now=1030)
                scope['auto_tick'](db, now=1089)
                self.assertEqual(probe.call_count, 0)
                scope['auto_tick'](db, now=1091)
                self.assertEqual(calls, ['metadata', 'subtitles'])
                self.assertEqual(db.execute('SELECT count(*) FROM media').fetchone()[0], 1)
                snapshot = [tuple(row) for row in db.execute('SELECT * FROM media')]
                self.assertEqual(video.read_bytes(), b'finished-copy')
                folder.rename(Path(temp)/'disconnected')
                scope['auto_tick'](db, now=1200)
                self.assertEqual(snapshot, [tuple(row) for row in db.execute('SELECT * FROM media')])
                self.assertEqual(calls, ['metadata', 'subtitles'])
            db.close()

    def test_existing_scan_lock_blocks_another_worker(self):
        with tempfile.TemporaryDirectory() as temp:
            env = dict(os.environ, XDG_DATA_HOME=temp+'/data', XDG_CONFIG_HOME=temp+'/config', XDG_STATE_HOME=temp+'/state')
            directory = Path(temp)/'data/projektor'
            directory.mkdir(parents=True)
            with (directory/'auto.lock').open('a') as guard:
                fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
                result = subprocess.run(['python3','-c',SOURCE,'auto-tick'], env=env, capture_output=True, check=True)
                self.assertFalse(json.loads(result.stdout)['changed'])

    def test_service_install_and_disable_are_persistent_and_do_not_touch_cast(self):
        spec = importlib.util.spec_from_file_location('background', ROOT/'resources/background.py')
        background = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(background)
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'XDG_CONFIG_HOME':temp+'/config'}), patch.object(Path,'home',return_value=Path(temp)), patch.object(background,'systemctl') as ctl:
            self.assertTrue(background.configure('startup','print("test")')['enabled'])
            _, units = background.paths()
            self.assertIn('OnUnitInactiveSec=30s', (units/'projektor-library.timer').read_text())
            self.assertIn('WantedBy=timers.target', (units/'projektor-library.timer').read_text())
            self.assertIn('auto-tick', (units/'projektor-library.service').read_text())
            self.assertFalse(background.configure('disable','')['enabled'])
            ctl.reset_mock()
            self.assertFalse(background.configure('startup','')['enabled'])
            ctl.assert_not_called()
            self.assertTrue(background.configure('enable','print("new")')['enabled'])
            self.assertFalse(background.paths()[0].exists())
            self.assertFalse(any('cast' in str(call) for call in ctl.call_args_list))


if __name__ == '__main__':
    unittest.main()
