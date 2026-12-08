"""Server-issued cache versions survive expired cursors and reconcile only changed records."""
import unittest
import test_relay
from test_conversation_stream import Stream


class CacheSyncCase(unittest.TestCase):
    setUp=test_relay.ServerCase.setUp
    tearDown=test_relay.ServerCase.tearDown
    register=test_relay.ServerCase.register
    create_agent=test_relay.ServerCase.create_agent

    def test_message_hashes_reconcile_edits_deletions_and_expired_cursor(self):
        _,device=self.register();agent=self.create_agent()
        job=self.client.request('POST','/api/jobs',{'kind':'prompt','agent':agent['id'],'prompt':'large reply'})
        device.request('POST','/api/device/poll',{'capacity':1})
        prefix='already cached content '*1500
        device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'output':prefix}]})
        path='/api/agents/'+agent['id']+'/messages/sync'
        first=self.client.request('POST',path,{'versions':{}})
        self.assertEqual(len(first['messages']),2)
        unchanged=self.client.request('POST',path,{'versions':first['message_versions']})
        self.assertEqual(unchanged['messages'],[]);self.assertNotIn(prefix,str(unchanged))
        stream=Stream(self.url+'/api/agents/'+agent['id']+'/messages/stream?cached=1&cursor=expired:1',token=test_relay.TOKEN)
        try:self.assertEqual(stream.next()['event'],'reset')
        finally:stream.close()
        device.request('POST','/api/device/poll',{'active':[{'id':job['id'],'output':prefix+' suffix'}]})
        changed=self.client.request('POST',path,{'versions':first['message_versions']})
        self.assertEqual(len(changed['messages']),1);self.assertEqual(changed['messages'][0]['content'],prefix+' suffix')
        versions={**changed['message_versions'],'deleted-client-cache':'old'}
        deleted=self.client.request('POST',path,{'versions':versions})
        self.assertEqual(deleted['removed_ids'],['deleted-client-cache'])
        stream=Stream(self.url+'/api/agents/'+agent['id']+'/messages/stream?cached=1&cursor='+deleted['cursor'],token=test_relay.TOKEN)
        try:self.assertEqual(stream.next()['event'],'ready')
        finally:stream.close()

    def test_state_hashes_reuse_entities_across_view_changes(self):
        self.register();one=self.create_agent(name='one');two=self.create_agent(name='two')
        first=self.client.request('POST','/api/state/sync?selected='+one['id'],{'versions':{}})
        versions=first['cache_revisions']
        second=self.client.request('POST','/api/state/sync?selected='+two['id'],{'versions':versions})
        self.assertTrue(all(not change['added'] for change in second['collections'].values()))
        self.assertTrue(any(op['path'][0]=='selected_agent' for op in second['ops']))
        self.client.request('POST','/api/agents/'+two['id']+'/settings',{'custom_title':'renamed'})
        changed=self.client.request('POST','/api/state/sync?selected='+two['id'],{'versions':second['cache_revisions']})
        self.assertEqual([a['id'] for a in changed['collections']['agents']['added']],[two['id']])
        self.assertEqual(changed['collections']['devices']['added'],[])
        self.assertNotIn('token_hash',str(changed))
