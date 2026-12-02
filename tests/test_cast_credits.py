import importlib.util
import io
import os
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, Mock

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('cast_service', ROOT/'resources/cast_service.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class CastCreditsTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.state = Path(self.temp.name)
        config_patch = patch.dict(os.environ, {'XDG_CONFIG_HOME': str(self.state)})
        config_patch.start(); self.addCleanup(config_patch.stop)
        (self.state/'projektor').mkdir()
        (self.state/'projektor/settings.json').write_text('{"autoplay_seconds":5}')
        self.patch = patch.object(module, 'STATE', self.state)
        self.patch.start()
        self.addCleanup(self.patch.stop)
        self.now = 100.0
        self.clock = patch.object(module.time, 'monotonic', lambda: self.now)
        self.clock.start()
        self.addCleanup(self.clock.stop)
        self.service = module.Service()
        self.service.request = {'path':'movie', 'title':'Movie'}
        self.service.item = {'Path':'movie','Name':'Movie'}
        self.service.pending = [{'Path':'next','Name':'Next movie'}]
        self.service.child = Mock(stdin=io.StringIO())
        self.value = dict(event='status',valid=True,position=120,duration=180,state='PLAYING')
        (self.state/'credits.json').write_text(json.dumps({'movie':120}))

    def begin(self):
        self.service.last_status = dict(self.value)
        self.service.update_countdown(self.value)
        self.service.publish(dict(self.value))

    def test_mark_countdown_and_single_transition(self):
        self.begin()
        self.assertEqual(self.service.snapshot['countdown']['seconds'],5)
        self.now += 4.9
        self.service.tick_countdown()
        self.assertEqual(self.service.child.stdin.getvalue(),'')
        self.now += .1
        self.service.tick_countdown()
        self.service.tick_countdown()
        self.assertEqual(json.loads(self.service.child.stdin.getvalue()),{'command':'stop'})
        self.assertTrue(json.loads((self.state/'cast-progress.json').read_text())['movie']['finished'])
        self.service.launch_next = Mock()
        self.service.worker_exit()
        self.service.launch_next.assert_called_once()

    def test_cancel_keeps_credits_and_suppresses_end_jump(self):
        self.begin()
        self.service.control({'command':'cancel-next'})
        self.now += 10
        self.service.tick_countdown()
        self.service.update_countdown({**self.value,'finished':True})
        self.assertIsNone(self.service.deadline)
        self.assertEqual(self.service.child.stdin.getvalue(),'')
        self.service.finished = True
        self.service.launch_next = Mock()
        self.service.worker_exit()
        self.service.launch_next.assert_not_called()
        self.assertEqual(self.service.snapshot['event'],'ended')

    def test_attach_restores_current_countdown(self):
        self.begin()
        self.now += 2
        self.service.control({'command':'attach'})
        self.assertEqual(self.service.snapshot['countdown'],{'seconds':3,'title':'Next movie','item':self.service.pending[0]})

    def test_seek_before_mark_rearms(self):
        self.begin()
        self.service.update_countdown({**self.value,'position':100})
        self.assertIsNone(self.service.deadline)
        self.now += 2
        self.service.update_countdown(self.value)
        self.assertEqual(self.service.deadline,107)

    def test_eof_waits_even_after_worker_exits(self):
        (self.state/'credits.json').unlink()
        self.value.update(finished=True,position=180,state='IDLE')
        self.service.finished = True
        self.begin()
        self.service.launch_next = Mock()
        self.service.worker_exit()
        self.assertTrue(self.service.snapshot['active'])
        self.service.launch_next.assert_not_called()
        self.now += 5
        self.service.tick_countdown()
        self.service.launch_next.assert_called_once()

    def test_no_candidate_or_disabled_autoplay(self):
        self.service.pending=[]
        self.begin()
        self.assertIsNone(self.service.deadline)
        self.service.pending=[{'Path':'next','Name':'Next'}]
        self.service.autoplay=False
        self.begin()
        self.assertIsNone(self.service.deadline)

    def test_bad_or_other_title_marker(self):
        for text in ('invalid', '[]', '{"other":120}', '{"movie":-1}', '{"movie":200}', '{"movie":true}'):
            (self.state/'credits.json').write_text(text)
            self.assertFalse(self.service.credits_reached(self.value))

    def test_configurable_delay_and_default(self):
        config=self.state/'projektor/settings.json'
        for content, expected in [('{}',10), ('{"autoplay_seconds":25}',25), ('{"autoplay_seconds":0}',10), ('{"autoplay_seconds":121}',10), ('invalid',10)]:
            config.write_text(content)
            self.assertEqual(module.countdown_delay(),expected)
            self.service.deadline=None
            self.begin()
            self.assertEqual(self.service.deadline,self.now+expected)

    def test_stop_clears_countdown(self):
        self.begin()
        self.service.control({'command':'stop'})
        self.now += 6
        self.service.tick_countdown()
        self.assertTrue(self.service.stopping)
        self.assertIsNone(self.service.deadline)
        self.service.launch_next=Mock()
        self.service.worker_exit()
        self.service.launch_next.assert_not_called()


if __name__ == '__main__':
    unittest.main()
