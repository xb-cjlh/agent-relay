import json
import time
import unittest
from scripts.devtools import APIError, Client
from test_conversation_stream import Stream
import test_relay as fixtures
from test_relay import TOKEN


def tool(id='call', status='running', output='', at=None):
    at = at or time.time()
    return dict(id=id, name='Shell', input='go test ./...', output=output,
                status=status, started_at=at, updated_at=at)


class ToolActivityCase(unittest.TestCase):
    setUp = fixtures.ServerCase.setUp
    tearDown = fixtures.ServerCase.tearDown
    register = fixtures.ServerCase.register
    create_agent = fixtures.ServerCase.create_agent
    prompt = fixtures.ServerCase.prompt

    def test_job_live_activity_streams_without_polluting_chat_and_survives_completion(self):
        _, device = self.register()
        agent = self.create_agent()
        job = self.prompt(agent)
        device.request('POST', '/api/device/poll', {'capacity': 1})
        stream = Stream(self.url+'/api/agents/'+agent['id']+'/messages/stream', TOKEN)
        self.addCleanup(stream.close)
        snapshot = stream.next()['json']
        self.assertEqual(snapshot['tool_activity'], [])
        entry = tool()
        device.request('POST', '/api/device/poll', {'active': [{'id': job['id'], 'tool_activity': [entry]}]})
        delta = stream.until(lambda e: e['json'].get('metadata', {}).get('tool_activity'))
        self.assertEqual(delta['json']['metadata']['tool_activity'], [entry])
        self.assertEqual(delta['json']['messages'], [])
        entry.update(status='succeeded', output='PASS', updated_at=time.time())
        device.request('POST', '/api/device/jobs/'+job['id']+'/complete', {'status':'succeeded', 'output':'Done', 'tool_activity':[entry]})
        view = self.client.request('GET', '/api/agents/'+agent['id']+'/messages')
        self.assertEqual(view['tool_activity'], [entry])
        self.assertEqual([m['content'] for m in view['messages']], ['hello','Done'])
        # Public sharing contains only the user's selected chat content.
        share = self.client.request('POST', '/api/agents/'+agent['id']+'/shares', {})
        public = Client(self.url, share['token']).request('GET','/api/shared/conversation')
        self.assertNotIn('tool_activity',public)
        self.assertNotIn('go test',json.dumps(public))

    def test_native_activity_is_deduplicated_and_cannot_cross_device_boundaries(self):
        identity, device = self.register()
        _, other = self.register('other')
        entry = tool()
        session = dict(kind='claude', session_id='native-tools', name='Native', cwd=str(self.root),
                       updated_at=1000, busy=True, messages=[], tool_activity=[entry])
        device.request('POST','/api/device/poll',{'sessions':[session]})
        agent = next(a for a in self.client.request('GET','/api/state')['agents'] if a['device_id']==identity['id'])
        job = self.prompt(agent)
        # Use an idle session so the queued job can be claimed.
        session['busy'] = False
        device.request('POST','/api/device/poll',{'sessions':[session], 'capacity':1})
        previous_activity=next(a['last_activity'] for a in self.client.request('GET','/api/state')['agents'] if a['id']==agent['id'])
        entry.update(status='succeeded',output='complete',updated_at=time.time())
        device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'tool_activity':[entry]}]})
        other.request('POST','/api/device/poll',{'active':[{'id':job['id'],'tool_activity':[tool('foreign',output='secret')]}]})
        view = self.client.request('GET','/api/agents/'+agent['id']+'/messages')
        self.assertEqual(view['tool_activity'],[entry])
        self.assertEqual(next(a['last_activity'] for a in self.client.request('GET','/api/state')['agents'] if a['id']==agent['id']),previous_activity)
        self.assertNotIn('tool_activity',view['agent'])

    def test_invalid_logs_are_rejected_and_legacy_polls_do_not_erase_logs(self):
        _, device = self.register()
        agent = self.create_agent()
        job = self.prompt(agent)
        device.request('POST','/api/device/poll',{'capacity':1})
        entry=tool()
        device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'tool_activity':[entry]}]})
        for invalid in ([tool(status='invented')],[tool(output='x'*4001)],[entry,entry],{},[dict(entry,updated_at=-1)]):
            with self.assertRaises(APIError) as error:
                device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'tool_activity':invalid}]})
            self.assertEqual(error.exception.status,400)
        device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'output':'answer'}]})
        view=self.client.request('GET','/api/agents/'+agent['id']+'/messages')
        self.assertEqual(view['tool_activity'],[entry])


if __name__ == '__main__': unittest.main()
