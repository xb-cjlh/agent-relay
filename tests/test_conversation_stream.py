"""SSE snapshots, byte deltas, replay, auth isolation, and old-history pagination."""
import hashlib
import json
import queue
import socket
import threading
import time
import unittest
import urllib.request
import urllib.error
from scripts.devtools import Client
import test_relay


class Stream:
    def __init__(self, url, token=None, cursor=None, cookie=None):
        headers = {'Accept': 'text/event-stream'}
        if token: headers['Authorization'] = 'Bearer ' + token
        if cursor: headers['Last-Event-ID'] = cursor
        if cookie: headers['Cookie'] = 'relay_session=' + cookie
        self.response = urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=10)
        self.headers = self.response.headers
        self.events = queue.Queue()
        def read():
            event = {}
            try:
                while True:
                    line = self.response.readline()
                    if not line: break
                    line = line.decode().rstrip('\r\n')
                    if not line:
                        if 'data' in event:
                            event['json'] = json.loads(event['data'])
                            self.events.put(event)
                        event = {}
                    elif not line.startswith(':'):
                        field, _, value = line.partition(':')
                        if field == 'data' and field in event: event[field] += '\n' + value.lstrip(' ')
                        else: event[field] = value.lstrip(' ')
            except (OSError, ValueError, AttributeError): pass
        self.thread = threading.Thread(target=read, daemon=True)
        self.thread.start()
    def next(self, timeout=5): return self.events.get(timeout=timeout)
    def until(self, predicate, timeout=8):
        end = time.monotonic() + timeout
        while True:
            event = self.next(max(.01, end - time.monotonic()))
            if predicate(event): return event
    def close(self):
        try: self.response.fp.raw._sock.shutdown(socket.SHUT_RDWR)
        except (OSError, AttributeError): pass
        self.response.close()
        self.thread.join(timeout=2)


class ConversationStreamCase(unittest.TestCase):
    setUp = test_relay.ServerCase.setUp
    tearDown = test_relay.ServerCase.tearDown
    register = test_relay.ServerCase.register
    create_agent = test_relay.ServerCase.create_agent
    prompt = test_relay.ServerCase.prompt

    def stream(self, agent, **kwargs):
        stream = Stream(self.url + '/api/agents/' + agent['id'] + '/messages/stream', **({'token':test_relay.TOKEN} | kwargs))
        self.addCleanup(stream.close)
        return stream

    def test_snapshot_idle_growth_completion_and_replay(self):
        _, device = self.register()
        agent = self.create_agent()
        job = self.prompt(agent)
        device.request('POST', '/api/device/poll', {'capacity': 1})
        prefix = 'already delivered 🙂\n' * 500
        device.request('POST', '/api/device/poll', {'active':[{'id':job['id'], 'output':prefix}]})
        stream = self.stream(agent)
        snapshot = stream.next()
        self.assertEqual(snapshot['event'], 'snapshot')
        self.assertEqual(stream.headers['Content-Type'], 'text/event-stream')
        self.assertEqual(stream.headers['X-Accel-Buffering'], 'no')
        self.assertEqual(snapshot['json']['messages'][-1]['content'], prefix)
        # Idle connections do not repeat bodies.
        with self.assertRaises(queue.Empty): stream.next(timeout=1.3)
        stream.close()
        device.request('POST', '/api/device/poll', {'active':[{'id':job['id'], 'output':prefix+'next🙂'}]})
        # Last-Event-ID replays the delta instead of another full page.
        replay = self.stream(agent, cursor=snapshot['id'])
        change = replay.until(lambda e: e['event']=='delta' and e['json']['patches'])
        self.assertNotIn(prefix, change['data'])
        self.assertLess(len(change['data']), 2000)
        self.assertTrue(any(op['op']=='append' and op['value']=='next🙂' for p in change['json']['patches'] for op in p['ops']))
        device.request('POST', '/api/device/jobs/'+job['id']+'/complete', {'status':'succeeded','output':prefix+'next🙂'})
        final = replay.until(lambda e: e['json'].get('metadata',{}).get('active_jobs')==[])
        self.assertTrue(any(op.get('value')=='succeeded' for p in final['json']['patches'] for op in p['ops']))
        fresh = self.stream(agent, cursor='old-server:1').next()
        self.assertEqual(fresh['event'],'snapshot')
        self.assertEqual(fresh['json']['messages'][-1]['content'],prefix+'next🙂')

    def test_browser_cookie_revocation_and_other_account(self):
        self.register();agent = self.create_agent();self.prompt(agent,'private')
        raw = 'c' * 43
        self.server.database.execute("INSERT INTO auth_sessions(token_hash,user_id,expires_at) VALUES(?,'fixture',4102444800)",(hashlib.sha256(raw.encode()).hexdigest(),))
        stream = self.stream(agent,token=None,cookie=raw)
        self.assertEqual(stream.next()['event'],'snapshot')
        self.server.database.execute('DELETE FROM auth_sessions WHERE token_hash=?',(hashlib.sha256(raw.encode()).hexdigest(),))
        self.assertEqual(stream.until(lambda e:e['event']=='access-denied')['json']['status'],401)
        other = 'sk-relay_'+'o'*43
        self.server.database.execute("INSERT INTO app_users(id,email,display_name,created_at) VALUES('other','other@example.invalid','Other',0)")
        self.server.database.execute("INSERT INTO agent_keys(id,user_id,name,token_hash,token_prefix,created_at,expires_at) VALUES('other-key','other','Other',?,?,0,4102444800)",(hashlib.sha256(other.encode()).hexdigest(),other[:17]))
        with self.assertRaises(urllib.error.HTTPError) as error: self.stream(agent,token=other)
        self.assertEqual(error.exception.code,404)
        with self.assertRaises(urllib.error.HTTPError) as error: self.stream(agent,token='invalid')
        self.assertEqual(error.exception.code,401)

    def test_history_and_suppressed_message_removal(self):
        identity, device = self.register()
        stamp = time.time()-200
        native = [{'id':str(i),'role':'assistant','content':'message '+str(i),'created_at':stamp+i} for i in range(120)]
        session = {'kind':'codex','session_id':'history','cwd':str(self.root),'name':'history','messages':native}
        device.request('POST','/api/device/poll',{'sessions':[session]})
        agent = self.client.request('GET','/api/state')['agents'][0]
        stream = self.stream(agent)
        snapshot=stream.next()['json']
        self.assertEqual(len(snapshot['messages']),100);self.assertTrue(snapshot['has_more'])
        oldest=snapshot['messages'][0]
        from urllib.parse import quote
        history=self.client.request('GET','/api/agents/'+agent['id']+'/messages?before='+quote(str(oldest['created_at'])+'|'+oldest['id']))
        self.assertEqual(len(history['messages']),20)
        # A client has no patch baseline for messages outside its first page.
        session['messages']=[{**native[0],'content':'corrected old history'}]
        device.request('POST','/api/device/poll',{'sessions':[session]})
        old_change=stream.until(lambda e:any(m['content']=='corrected old history' for m in e['json'].get('messages',[])))
        self.assertEqual(old_change['event'],'delta')
        removed=snapshot['messages'][-1]['id']
        session['messages']=[{**native[-1],'content':'','internal':True}]
        device.request('POST','/api/device/poll',{'sessions':[session]})
        delta=stream.until(lambda e:removed in e['json'].get('removed_ids',[]))
        self.assertEqual(delta['event'],'delta')
