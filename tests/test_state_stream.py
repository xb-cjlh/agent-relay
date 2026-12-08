"""State SSE: meaningful changes only, scoped membership, replay and access revocation."""
import hashlib
import queue
import time
import unittest
import urllib.parse
import urllib.error
import test_relay
from test_conversation_stream import Stream


class StateStreamCase(unittest.TestCase):
    setUp = test_relay.ServerCase.setUp
    tearDown = test_relay.ServerCase.tearDown
    register = test_relay.ServerCase.register
    create_agent = test_relay.ServerCase.create_agent

    def stream(self, query='', **kwargs):
        stream=Stream(self.url+'/api/state/stream?view=web&'+query,**({'token':test_relay.TOKEN}|kwargs))
        self.addCleanup(stream.close)
        return stream

    def test_heartbeat_is_silent_but_online_transition_is_sent(self):
        identity,device=self.register();self.create_agent()
        stream=self.stream()
        snapshot=stream.next()
        self.assertEqual(snapshot['event'],'snapshot')
        self.assertNotIn('server_time',snapshot['json'])
        self.assertNotIn('last_seen',snapshot['json']['devices'][0])
        device.request('POST','/api/device/poll',{})
        with self.assertRaises(queue.Empty):stream.next(timeout=1.3)
        self.server.database.execute('UPDATE devices SET last_seen=0 WHERE id=?',(identity['id'],))
        delta=stream.until(lambda e:'devices' in e['json'].get('collections',{}))
        self.assertNotIn('agents',delta['json']['collections'])
        ops=delta['json']['collections']['devices']['patches'][0]['ops']
        self.assertIn({'op':'set','path':['online'],'value':False},ops)
        self.assertLess(len(delta['data']),500)

    def test_filters_membership_replay_and_reset(self):
        identity,_=self.register()
        first=self.create_agent(name='keep one');second=self.create_agent(name='hidden two')
        for agent in [first,second]:self.client.request('POST','/api/agents/'+agent['id']+'/settings',{'favorite':True})
        query=urllib.parse.urlencode({'organization':'favorites','device':identity['id'],'q':'keep','selected':second['id']})
        stream=self.stream(query);initial=stream.next()
        self.assertEqual([a['id'] for a in initial['json']['agents']],[first['id']])
        self.assertEqual(initial['json']['selected_agent']['id'],second['id'])
        stream.close()
        self.client.request('POST','/api/agents/'+second['id']+'/settings',{'custom_title':'keep second'})
        replay=self.stream(query,cursor=initial['id'])
        delta=replay.until(lambda e:e['event']=='delta' and e['json'].get('collections',{}).get('agents',{}).get('added'))
        self.assertEqual(delta['json']['collections']['agents']['added'][0]['id'],second['id'])
        self.client.request('POST','/api/agents/'+first['id']+'/settings',{'favorite':False})
        removed=replay.until(lambda e:first['id'] in e['json'].get('collections',{}).get('agents',{}).get('removed_ids',[]))
        self.assertEqual(removed['event'],'delta')
        fresh=self.stream(query,cursor='old-epoch:1').next()
        self.assertEqual(fresh['event'],'snapshot')
        self.assertEqual([a['id'] for a in fresh['json']['agents']],[second['id']])

    def test_auth_account_scope_and_cookie_revocation(self):
        self.register();agent=self.create_agent(name='private session')
        other='sk-relay_'+'s'*43
        self.server.database.execute("INSERT INTO app_users(id,email,display_name,created_at) VALUES('state-other','state@example.invalid','Other',0)")
        self.server.database.execute("INSERT INTO agent_keys(id,user_id,name,token_hash,token_prefix,created_at,expires_at) VALUES('state-other-key','state-other','Other',?,?,0,4102444800)",(hashlib.sha256(other.encode()).hexdigest(),other[:17]))
        isolated=self.stream(urllib.parse.urlencode({'selected':agent['id']}),token=other).next()['json']
        self.assertEqual(isolated['devices'],[]);self.assertEqual(isolated['agents'],[]);self.assertIsNone(isolated['selected_agent'])
        raw='s'*43
        self.server.database.execute("INSERT INTO auth_sessions(token_hash,user_id,expires_at) VALUES(?,'fixture',4102444800)",(hashlib.sha256(raw.encode()).hexdigest(),))
        cookie=self.stream(token=None,cookie=raw);self.assertEqual(cookie.next()['event'],'snapshot')
        self.server.database.execute('DELETE FROM auth_sessions WHERE token_hash=?',(hashlib.sha256(raw.encode()).hexdigest(),))
        self.assertEqual(cookie.until(lambda e:e['event']=='access-denied')['json']['status'],401)
        with self.assertRaises(urllib.error.HTTPError) as error:self.stream(token='bad')
        self.assertEqual(error.exception.code,401)
