import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import Mock, patch

ROOT=Path(__file__).resolve().parents[1]
SOURCE='\n'.join((ROOT/'resources'/name).read_text() for name in ('metadata.py','automation.py','local_catalog.py'))

class RatingTests(unittest.TestCase):
    def setUp(self):
        self.scope={'__name__':'test'}
        exec(SOURCE,self.scope)
        self.scope['ratings_key']=lambda:'private-key'
        self.db=sqlite3.connect(':memory:'); self.db.row_factory=sqlite3.Row
        self.db.execute('CREATE TABLE ratings_cache(path TEXT PRIMARY KEY, imdb_id TEXT, data TEXT, updated INTEGER)')
        self.addCleanup(self.db.close)

    def response(self, data):
        response=Mock();response.read.return_value=json.dumps(data).encode()
        response.__enter__=Mock(return_value=response);response.__exit__=Mock(return_value=False)
        return patch('urllib.request.urlopen',return_value=response)

    def test_sources_and_missing_scores(self):
        with self.response({'Response':'True','imdbID':'tt0088763','Ratings':[
            {'Source':'Internet Movie Database','Value':'8.5/10'},
            {'Source':'Rotten Tomatoes','Value':'93%'},
            {'Source':'Metacritic','Value':'99/100'}]}):
            self.assertEqual(self.scope['omdb']('tt0088763'),{'IMDb':8.5,'Rotten Tomatoes':93})
        with self.response({'Response':'True','imdbID':'tt0088763','Ratings':[{'Source':'Rotten Tomatoes','Value':'N/A'}]}):
            self.assertEqual(self.scope['omdb']('tt0088763'),{})

    def test_cache_and_changed_identity(self):
        api=Mock(return_value={'IMDb':8.5});self.scope['omdb']=api
        item={'ProviderIds':{'Imdb':'tt0088763'}}
        self.db.execute('INSERT INTO ratings_cache VALUES(?,?,?,0)',('movie','tt0088763','{"Rotten Tomatoes":93}'))
        self.assertTrue(self.scope['refresh_ratings'](self.db,'movie',item))
        self.assertFalse(self.scope['refresh_ratings'](self.db,'movie',item))
        self.assertEqual(api.call_count,1)
        self.assertEqual(json.loads(self.db.execute('SELECT data FROM ratings_cache').fetchone()[0]),{'IMDb':8.5,'Rotten Tomatoes':93})
        self.scope['refresh_ratings'](self.db,'movie',{'ProviderIds':{'Imdb':'tt0096874'}})
        self.assertEqual(json.loads(self.db.execute('SELECT data FROM ratings_cache').fetchone()[0]),{'IMDb':8.5})

    def test_errors_do_not_expose_key_or_cache_failure(self):
        with self.response({'Response':'False','Error':'Invalid API key! private-key'}):
            with self.assertRaises(ValueError) as error:self.scope['omdb']('tt0088763')
            self.assertNotIn('private-key',str(error.exception))
        self.scope['omdb']=Mock(side_effect=ValueError('unavailable'))
        with self.assertRaises(ValueError):self.scope['refresh_ratings'](self.db,'movie',{'ProviderIds':{'Imdb':'tt0088763'}})
        self.assertEqual(self.db.execute('SELECT count(*) FROM ratings_cache').fetchone()[0],0)

if __name__=='__main__':unittest.main()
