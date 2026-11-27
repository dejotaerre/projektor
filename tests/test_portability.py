import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


def module(path):
    spec = importlib.util.spec_from_file_location('tested', path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


class PortabilityTests(unittest.TestCase):
    def test_install_uses_selected_home_and_keeps_unrelated_files(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / 'source'
            home = Path(temp) / 'a user'
            (root / 'target/release').mkdir(parents=True)
            (root / 'target/release/projektor').write_text('test executable')
            (root / 'resources').mkdir()
            for name in ['site.dejotaerre.Projektor.desktop', 'site.dejotaerre.Projektor.service']:
                (root / name).write_text((ROOT / name).read_text())
            (root / 'resources/projektor-icon.svg').write_text('<svg/>')
            with patch('shutil.which', return_value=None):
                module(ROOT / 'scripts/install.py').install(root, home)
            self.assertTrue((home / '.local/bin/projektor').is_file())
            text = (home / '.local/share/applications/site.dejotaerre.Projektor.desktop').read_text()
            self.assertIn('Exec="' + str(home / '.local/bin/projektor') + '"', text)
            self.assertNotIn('Exec=projektor', text)

    def test_metadata_uses_selected_language_and_system_fallback(self):
        scope = {'__name__': 'tested'}
        exec('\n'.join((ROOT / 'resources' / p).read_text() for p in ['metadata.py', 'automation.py', 'local_catalog.py']), scope)
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {'XDG_CONFIG_HOME': temp, 'LC_ALL': 'pt_BR.UTF-8'}):
            config = Path(temp) / 'projektor/settings.json'
            config.parent.mkdir()
            for choice, expected in [(0, 'pt-BR'), (1, 'es-ES'), (2, 'en-US'), (3, 'pt-BR')]:
                config.write_text(json.dumps({'interface_language': choice}))
                self.assertEqual(scope['metadata_language'](), expected)
            config.write_text('{}')
            with patch.dict(os.environ, {'LC_ALL': 'fr_FR.UTF-8'}):
                self.assertEqual(scope['metadata_language'](), 'en-US')

    def test_cast_cleanup_preserves_locked_sessions(self):
        import fcntl
        cast = module(ROOT / 'resources/cast.py')
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            active = directory / 'session-active'
            stale = directory / 'session-stale'
            active.mkdir(); stale.mkdir()
            with (active / '.active').open('w') as lease:
                fcntl.flock(lease, fcntl.LOCK_EX)
                cast.remove_stale_sessions(directory)
                self.assertTrue(active.exists())
                self.assertFalse(stale.exists())
            cast.remove_stale_sessions(directory)
            self.assertFalse(active.exists())

    def test_all_local_images_and_document_links_exist(self):
        import re
        for doc in [ROOT / 'README.md', *list((ROOT / 'docs').glob('*.md'))]:
            for target in re.findall(r'\]\(([^ )]+)\)', doc.read_text()):
                if target.startswith(('https://', 'http://', '#')):
                    continue
                self.assertTrue((doc.parent / target.split('#')[0]).is_file(), (doc, target))


if __name__ == '__main__':
    unittest.main()
