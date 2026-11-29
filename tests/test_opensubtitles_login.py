import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import urllib.error

ROOT=Path(__file__).resolve().parents[1]

class AccountTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.env=patch.dict(os.environ,{'XDG_CONFIG_HOME':self.tmp.name,'XDG_DATA_HOME':self.tmp.name})
        self.env.start()
        self.s={'__name__':'tested'}
        exec('\n'.join((ROOT/'resources'/n).read_text() for n in ['metadata.py','automation.py','local_catalog.py']),self.s)
        self.key=Path(self.tmp.name)/'projektor/opensubtitles.json'
        self.key.parent.mkdir();self.key.write_text(json.dumps({'key':'test-key'}))
    def tearDown(self):
        self.env.stop();self.tmp.cleanup()
    def response(self,value):return io.BytesIO(json.dumps(value).encode())
    def test_login_routes_account_requests_and_never_stores_password(self):
        calls=[]
        def request(req,**kwargs):
            calls.append(req)
            if req.full_url.endswith('/login'):
                self.assertIsNone(req.get_header('Authorization'))
                return self.response({'token':'session-token','base_url':'vip-api.opensubtitles.com','user':{'allowed_downloads':100}})
            self.assertEqual(req.get_header('Authorization'),'Bearer session-token')
            return self.response({'data':{'remaining_downloads':85,'allowed_downloads':100}})
        with patch('urllib.request.urlopen',side_effect=request),patch('sys.stdin',io.StringIO('{"username":"tester","password":"secret-password"}')):
            result=self.s['subtitle_command']('subtitles-login')
        self.assertEqual(result['remaining_downloads'],85)
        self.assertTrue(calls[1].full_url.startswith('https://vip-api.opensubtitles.com/'))
        session=self.s['subtitle_session_path']()
        self.assertNotIn('secret-password',session.read_text())
        self.assertEqual(session.stat().st_mode & 0o777,0o600)
        self.assertEqual(json.loads(self.key.read_text()),{'key':'test-key'})
    def test_anonymous_mode_and_logout_keep_api_key(self):
        def request(req,**kwargs):
            self.assertEqual(req.get_header('Api-key'),'test-key')
            self.assertIsNone(req.get_header('Authorization'))
            return self.response({})
        with patch('urllib.request.urlopen',side_effect=request):self.s['subtitle_api']('subtitles')
        self.s['save_subtitle_session']({'token':'old','base_url':'api.opensubtitles.com'})
        with patch('urllib.request.urlopen',side_effect=OSError()):
            result=self.s['subtitle_command']('subtitles-logout')
        self.assertFalse(result['authenticated'])
        self.assertFalse(self.s['subtitle_session_path']().exists())
        self.assertTrue(self.key.exists())
    def test_errors_distinguish_quota_session_and_forbidden(self):
        self.s['save_subtitle_session']({'token':'old','base_url':'api.opensubtitles.com'})
        for code,body,expected in [(403,{'message':'download limit reached','remaining':0},'cupo'),(403,{},'denegó'),(401,{},'venció'),(429,{},'Demasiadas')]:
            error=urllib.error.HTTPError('https://api.opensubtitles.com',code,'error',{},self.response(body))
            with patch('urllib.request.urlopen',side_effect=error) as request:
                with self.assertRaisesRegex(ValueError,expected):self.s['subtitle_api']('download',body={'file_id':1})
                self.assertEqual(request.call_count,1)
        self.assertEqual(self.s['subtitle_session']()['token'],'old')
    def test_file_download_identifies_app_without_forwarding_secrets(self):
        def request(req,**kwargs):
            self.assertEqual(req.get_header('User-agent'),'Projektor v0.1')
            self.assertIsNone(req.get_header('Authorization'))
            self.assertIsNone(req.get_header('Api-key'))
            return io.BytesIO(b'1\n00:00:01,000 --> 00:00:02,000\nTest')
        with patch('urllib.request.urlopen',side_effect=request):
            self.assertIn(b'-->',self.s['subtitle_file']('https://www.opensubtitles.com/download/example'))
        with patch('urllib.request.urlopen') as request:
            with self.assertRaisesRegex(ValueError,'Enlace'):self.s['subtitle_file']('https://evil.example/test')
            request.assert_not_called()

    def test_rejects_untrusted_host_before_sending_credentials(self):
        self.s['save_subtitle_session']({'token':'old','base_url':'evil.example'})
        with patch('urllib.request.urlopen') as request:
            with self.assertRaisesRegex(ValueError,'Servidor'):self.s['subtitle_api']('infos/user')
            request.assert_not_called()

if __name__=='__main__':unittest.main()
