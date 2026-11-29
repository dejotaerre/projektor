import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class SeriesArtTests(unittest.TestCase):
    def test_scan_preserves_season_art_and_episode_still_over_series_backdrop(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {
            'XDG_DATA_HOME': temp, 'XDG_CONFIG_HOME': temp,
        }):
            scope = {'__name__': 'tested'}
            exec('\n'.join((ROOT/'resources'/name).read_text() for name in
                          ['metadata.py', 'automation.py', 'local_catalog.py']), scope)
            db = scope['connect']()
            try:
                db.execute("INSERT INTO folders(id,path,kind) VALUES(1,?,'series')", (temp,))
                show = {'Id': 'show', 'Name': 'Colony', 'Type': 'Series', 'Path': temp,
                        'SeasonPosters': {'1': '/art/season1.jpg'}}
                path = str(Path(temp)/'episode.mp4')
                Path(path).touch()
                episode = {'Id': 'episode', 'Name': 'Episode', 'Type': 'Episode', 'Path': path,
                           'EpisodeStill': '/art/episode.jpg', 'ParentIndexNumber': 1, 'IndexNumber': 4}
                put = scope['put']
                put(db, 1, show)
                put(db, 1, episode, 'show', 1, 4)
                show.pop('SeasonPosters')
                episode.pop('EpisodeStill')
                put(db, 1, show)
                put(db, 1, episode, 'show', 1, 4)
                db.execute("INSERT INTO metadata_overrides VALUES(?,'TMDB','1',?,0)",
                           (temp, json.dumps({'Name': 'Colony', 'LocalBackdrop': '/art/show.jpg'})))
                result = scope['query'](db, 'show')
                self.assertEqual(result['items'][0]['LocalBackdrop'], '/art/episode.jpg')
                raw = json.loads(db.execute("SELECT data FROM media WHERE id='show'").fetchone()[0])
                self.assertEqual(raw['SeasonPosters'], {'1': '/art/season1.jpg'})
            finally:
                db.close()
