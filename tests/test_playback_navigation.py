import json,os,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
class NavigationTests(unittest.TestCase):
 def test_episode_collection_and_recommendation_order(self):
  with tempfile.TemporaryDirectory() as temp,patch.dict(os.environ,{'XDG_DATA_HOME':temp,'XDG_CONFIG_HOME':temp}):
   scope={'__name__':'tested'}
   exec('\n'.join((ROOT/'resources'/n).read_text() for n in ['metadata.py','automation.py','local_catalog.py']),scope)
   db=scope['connect']()
   try:
    db.execute("INSERT INTO folders(id,path,kind) VALUES(1,?,'movies')",(temp,))
    def add(name,kind='Movie',season=0,episode=0,genre='Drama'):
     p=str(Path(temp)/(name+'.mp4'));Path(p).touch()
     item={'Id':name,'Name':name,'Path':p,'Type':kind,'ParentIndexNumber':season,'IndexNumber':episode,'Genres':[genre]}
     scope['put'](db,1,item,'series' if kind=='Episode' else None,season,episode);return p
    a=add('a','Episode',1,1);b=add('b','Episode',1,2);c=add('c','Episode',2,1)
    nav=scope['playback_navigation'];r=nav(db,b)
    self.assertEqual(r['previous']['Path'],a);self.assertEqual(r['next']['Path'],c)
    self.assertEqual([s['number'] for s in r['seasons']],[1,2])
    self.assertIsNone(nav(db,c)['next']);self.assertIsNone(nav(db,a)['previous'])
    m1=add('first');m2=add('second');solo=add('solo',genre='Comedy');similar=add('comedy',genre='Comedy')
    db.execute("INSERT INTO collections VALUES('set','Set','{}')")
    db.executemany("INSERT INTO collection_members(collection_id,path,position) VALUES('set',?,?)",[(m1,1),(m2,2)])
    db.execute("INSERT INTO collections VALUES('a-single','Single','{}')")
    db.execute("INSERT INTO collection_members VALUES('a-single',?,0)",(m1,))
    db.execute("INSERT INTO collections VALUES('solo-set','Solo','{}')")
    db.execute("INSERT INTO collection_members VALUES('solo-set',?,0)",(solo,))
    listed=scope['query'](db)['items']
    self.assertFalse(any(i.get('ChildCount')==1 for i in listed))
    self.assertEqual(nav(db,solo)['kind'],'recommended')
    self.assertEqual(nav(db,m1)['next']['Path'],m2)
    self.assertIsNone(nav(db,m2)['next'])
    self.assertEqual(nav(db,m2)['previous']['Path'],m1)
    self.assertEqual(nav(db,solo)['next']['Path'],similar)
    Path(similar).unlink();self.assertNotEqual(nav(db,solo)['next']['Path'],similar)
    auto=scope['next_autoplay']
    self.assertEqual(auto(db,m1)['Path'],m2)
    self.assertEqual(auto(db,m2)['Path'],solo)
    self.assertIsNone(auto(db,solo))
    self.assertEqual(auto(db,b)['Path'],c)
    self.assertIsNone(auto(db,c))
    self.assertIsNone(auto(db,add('song','Audio')))
    Path(m2).unlink()
    self.assertEqual(auto(db,m1)['Path'],solo)
    drama=add('related',genre='Drama')
    self.assertEqual(auto(db,m1)['Path'],drama)
    Path(drama).unlink();Path(solo).unlink()
    self.assertIsNone(auto(db,m1))
    Path(m2).touch()
    db.execute("UPDATE folders SET category='musicvideos' WHERE id=1")
    self.assertIsNone(auto(db,m1))

   finally:db.close()
