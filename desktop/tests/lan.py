"""Real Go TLS server ↔ Rust client: discovery, pins, path grants and updates."""
import base64
import hashlib
import hmac
import http.server
import json
import os
import pathlib
import queue
import subprocess
import tempfile
import threading
import time
from web_fixture import Fixture, Handler, ROOT

class Grants(Handler):
    def do_POST(self):
        self.server.requests.append(('POST',self.path))
        body=json.loads(self.rfile.read(int(self.headers.get('Content-Length',0))))
        assert self.path=='/api/devices/dev_fixture/direct-file',self.path
        claims={'aud':'relay-direct-v1','device':'dev_fixture','path':body['path'],'exp':int(time.time())+300}
        encoded=base64.urlsafe_b64encode(json.dumps(claims).encode()).decode().rstrip('=')
        secret=hashlib.sha256(b'fixture-secret').hexdigest().encode()
        sig=base64.urlsafe_b64encode(hmac.new(secret,encoded.encode(),hashlib.sha256).digest()).decode().rstrip('=')
        self.reply({'ticket':'rd1.'+encoded+'.'+sig,'expires_at':claims['exp']})

with tempfile.TemporaryDirectory() as directory:
    output=pathlib.Path(directory)/'peer.json'
    peer=subprocess.Popen(['go','test','./internal/relay','-run','^TestDirectFilesClientFixture$','-count=1'],cwd=ROOT,
                          env=dict(os.environ,RELAY_DIRECT_FIXTURE=str(output)),stdout=subprocess.DEVNULL)
    core=None;server=None
    try:
        deadline=time.monotonic()+20
        while not output.exists():
            assert peer.poll() is None,'Go fixture exited';assert time.monotonic()<deadline,'Go fixture timed out';time.sleep(.1)
        metadata=json.loads(output.read_text())
        assert metadata['direct']['addresses'],'Test requires a private LAN interface'
        server=Fixture(directory,local=False);server.RequestHandlerClass=Grants;server.start()
        server.device['capabilities']['direct_files']=metadata['direct']
        core=subprocess.Popen([str(ROOT/'desktop/target/debug/relay-core')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        messages=queue.Queue()
        def read():
            for line in core.stdout:messages.put(json.loads(line))
        threading.Thread(target=read,daemon=True).start();sequence=0
        def rpc(method,**args):
            global sequence
            sequence+=1;core.stdin.write(json.dumps({'id':sequence,'method':method,'args':args})+'\n');core.stdin.flush()
            deadline=time.monotonic()+15
            while time.monotonic()<deadline:
                result=messages.get(timeout=15)
                if result.get('id')==sequence:return result
            raise AssertionError('RPC timed out')
        assert rpc('web_session',server=server.base,cookie='f'*43)['result']['authenticated']
        # Wrong trusted certificate cannot discover/read the target service.
        correct=server.device['capabilities']['direct_files']['certificate']
        server.device['capabilities']['direct_files']['certificate']=metadata['wrong_certificate']
        assert rpc('fast_file',id='bad',device='dev_fixture',path=str(server.path))['result'] is None
        assert not any(method=='POST' for method,path in server.requests), 'Invalid peer must not receive a grant'
        server.device['capabilities']['direct_files']['certificate']=correct
        first=rpc('fast_file',id='lan',device='dev_fixture',path=str(server.path))['result']
        assert first and first['route']=='lan',first
        assert base64.b64decode(first['base64'])==server.path.read_bytes()
        server.path.write_text('# Changed over real TLS\n')
        update=messages.get(timeout=10)
        assert update=={'event':'fast_file','data':{'id':'lan'}},update
        assert base64.b64decode(rpc('native_file',id='lan')['result']['base64'])==server.path.read_bytes()
        assert all(path=='/api/devices/dev_fixture/direct-file' for method,path in server.requests if method=='POST')
        assert rpc('close_file',id='lan')['result']['ok']
        print(json.dumps({'same_subnet_discovery':True,'real_tls_transfer':True,'incorrect_pin_rejected':True,'signed_path_grant':True,'stat_watch_updates':True,'no_cloud_file_jobs':True}))
    finally:
        if core:core.stdin.close();core.wait(timeout=10)
        if server:server.shutdown();server.server_close()
        pathlib.Path(str(output)+'.stop').touch();peer.wait(timeout=10)
