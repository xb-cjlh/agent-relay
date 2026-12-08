import base64
import hashlib
import hmac
import json
import time
import unittest
from scripts.devtools import APIError, Client
import test_relay as server_tests

class DirectFilesTests(unittest.TestCase):
    setUp = server_tests.ServerCase.setUp
    tearDown = server_tests.ServerCase.tearDown

    def test_owner_grant_is_path_bound_and_device_scoped(self):
        direct={'version':1,'addresses':['192.168.1.42'],'port':12345,'certificate':'fixture-certificate'}
        identity=self.client.request('POST','/api/register',{'name':'LAN fixture','platform':'test','capabilities':{'direct_files':direct}})
        path='/api/devices/'+identity['id']+'/direct-file'
        grant=self.client.request('POST',path,{'path':'/tmp/report.md'})
        version,payload,signature=grant['ticket'].split('.')
        self.assertEqual(version,'rd1')
        claims=json.loads(base64.urlsafe_b64decode(payload+'='*(-len(payload)%4)))
        self.assertEqual(claims['path'],'/tmp/report.md')
        self.assertEqual(claims['device'],identity['id'])
        self.assertEqual(claims['aud'],'relay-direct-v1')
        self.assertTrue(time.time()+290<claims['exp']<=time.time()+301)
        key=hashlib.sha256(identity['token'].encode()).hexdigest().encode()
        expected=base64.urlsafe_b64encode(hmac.new(key,payload.encode(),hashlib.sha256).digest()).decode().rstrip('=')
        self.assertEqual(signature,expected)
        self.assertEqual(grant['direct'],direct)
        for body in ({'path':'/tmp/\nfile'},{'path':''}):
            with self.assertRaises(APIError) as error:self.client.request('POST',path,body)
            self.assertEqual(error.exception.status,400)
        with self.assertRaises(APIError) as error:Client(self.url,identity['token']).request('POST',path,{'path':'/tmp/report.md'})
        self.assertEqual(error.exception.status,403)
