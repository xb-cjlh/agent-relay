import hashlib
import unittest

from scripts.devtools import APIError, Client
import test_relay as relay_tests


class ModelsCase(unittest.TestCase):
    setUp = relay_tests.ServerCase.setUp
    tearDown = relay_tests.ServerCase.tearDown
    register = relay_tests.ServerCase.register
    create_agent = relay_tests.ServerCase.create_agent

    def enable_models(self, device):
        device.request('POST', '/api/device/poll', {'capabilities': {
            'codex': True, 'claude': True, 'unlimited_tasks': True, 'model_selection': True,
            'models': {'codex': [{'id': 'codex-one', 'name': 'Codex One'}],
                       'claude': [{'id': 'opus', 'name': 'Opus'}]}}})

    def test_create_select_reset_and_snapshot_per_message(self):
        _, device = self.register()
        self.enable_models(device)
        for kind, model in [('codex', 'codex-one'), ('claude', 'opus')]:
            agent = self.client.request('POST', '/api/agents', {
                'device': 'home', 'name': kind, 'kind': kind, 'cwd': str(self.root), 'model': model})
            path = '/api/agents/' + agent['id'] + '/settings'
            self.assertEqual(agent['model'], model)
            job = self.client.request('POST', '/api/jobs', {'kind': 'prompt', 'agent': agent['id'], 'prompt': 'first'})
            self.assertEqual(job['payload']['model'], model)
            self.client.request('POST', path, {'model': 'provider/custom-model[1m]'})
            self.assertEqual(self.client.request('GET', '/api/jobs/' + job['id'])['payload']['model'], model)
            explicit = self.client.request('POST', '/api/jobs', {'kind': 'prompt', 'agent': agent['id'], 'prompt': 'explicit default', 'model': ''})
            self.assertNotIn('model', explicit['payload'])
            self.client.request('POST', path, {'model': ''})
            self.assertEqual(self.client.request('GET', '/api/agents/' + agent['id'] + '/messages')['agent']['model'], '')
        self.assertEqual(self.client.request('GET', '/api/state')['devices'][0]['capabilities']['models']['claude'][0]['id'], 'opus')

    def test_validation_and_unupgraded_device(self):
        _, device = self.register()
        agent = self.create_agent()
        path = '/api/agents/' + agent['id'] + '/settings'
        with self.assertRaises(APIError) as error:
            self.client.request('POST', path, {'model': 'new-model'})
        self.assertEqual(error.exception.status, 409)
        self.enable_models(device)
        for value in [None, True, 1, ['opus'], '--model', 'space in model', 'x\ncommand', 'x' * 201]:
            with self.assertRaises(APIError) as error:
                self.client.request('POST', path, {'model': value, 'custom_title': 'must roll back'})
            self.assertEqual(error.exception.status, 400)
        saved = self.client.request('GET', '/api/agents/' + agent['id'] + '/messages')['agent']
        self.assertEqual(saved['model'], '')
        self.assertEqual(saved['custom_title'], '')

    def test_queue_does_not_silently_ignore_model_after_daemon_downgrade(self):
        _, device = self.register()
        agent = self.create_agent()
        plain = self.client.request('POST', '/api/jobs', {'kind': 'prompt', 'agent': agent['id'], 'prompt': 'default'})
        self.assertEqual(device.request('POST', '/api/device/poll', {'capacity': 1})['jobs'][0]['id'], plain['id'])
        device.request('POST', '/api/device/jobs/' + plain['id'] + '/complete', {'status': 'succeeded'})
        self.enable_models(device)
        job = self.client.request('POST', '/api/jobs', {'kind': 'prompt', 'agent': agent['id'], 'prompt': 'selected', 'model': 'codex-one'})
        reply = device.request('POST', '/api/device/poll', {'capacity': 1, 'capabilities': {'codex': True, 'unlimited_tasks': True}})
        self.assertEqual(reply['jobs'], [])
        self.assertEqual(self.client.request('GET', '/api/jobs/' + job['id'])['status'], 'failed')

    def test_preferences_keep_account_and_device_boundaries(self):
        _, device = self.register()
        self.enable_models(device)
        agent = self.create_agent()
        path = '/api/agents/' + agent['id'] + '/settings'
        key = 'sk-relay_' + 'x' * 43
        self.server.database.execute("INSERT INTO app_users(id,display_name,created_at) VALUES('other','Other',0)")
        self.server.database.execute("INSERT INTO agent_keys(id,user_id,name,token_hash,token_prefix,created_at,expires_at) VALUES('other-key','other','Fixture',?,'fixture',0,4102444800)", (hashlib.sha256(key.encode()).hexdigest(),))
        for client, status in [(Client(self.url, key), 404), (device, 403)]:
            with self.assertRaises(APIError) as error:
                client.request('POST', path, {'model': 'opus'})
            self.assertEqual(error.exception.status, status)
