"""Exercise the shipped JSON-lines boundary against an isolated local API fixture."""
import hashlib
import http.server
import json
import os
import pathlib
import queue
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
binary = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / 'target/debug/relay-core'
hardware = subprocess.check_output(['/usr/sbin/ioreg', '-rd1', '-c', 'IOPlatformExpertDevice'], text=True)
hardware = next(s for s in hardware.splitlines() if '"IOPlatformUUID"' in s).split('=')[1].strip().strip('"')
machine = hashlib.sha256(f'relay-machine-v1:{hardware}:{os.getuid()}:physical'.encode()).hexdigest()
requests = []

class API(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        requests.append(self.path)
        if self.path == '/api/auth/session':
            body = {'authenticated': True, 'user': {'id': 'fixture', 'email': 'fixture@example.invalid'}}
        elif self.path.startswith('/api/state'):
            body = {'devices': [{'id':'fixture', 'name':'Fixture Mac', 'machine_id':machine, 'online':True}], 'agents':[]}
        elif self.path.startswith('/api/agents?'):
            assert 'through=' not in self.path, 'History pagination must not include the polling window'
            assert 'before=' in self.path
            body = {'agents': [], 'has_more':False, 'next_cursor':None}
        elif self.path == '/api/agents/fixture-agent/messages':
            body = {'agent':{'id':'fixture-agent','name':'Fixture','device_id':'fixture','kind':'codex','cwd':'/tmp'},
                    'messages':[{'id':'m1','role':'user','content':'hello','created_at':1},
                                {'id':'m2','role':'assistant','content':'world','created_at':2}],
                    'has_more':False,'active_jobs':[]}
        else:
            self.send_error(404); return
        self.send_response(200); self.end_headers(); self.wfile.write(json.dumps(body).encode())
    def log_message(self, *args):
        pass

server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), API)
threading.Thread(target=server.serve_forever, daemon=True).start()
with tempfile.TemporaryDirectory() as directory:
    process = subprocess.Popen([str(binary)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                               env=dict(os.environ, HOME=directory))
    messages = queue.Queue()
    def read():
        for line in process.stdout:
            messages.put(json.loads(line))
    threading.Thread(target=read, daemon=True).start()
    sequence = 0
    def rpc(method, **args):
        global sequence
        sequence += 1
        process.stdin.write(json.dumps({'id':sequence,'method':method,'args':args})+'\n'); process.stdin.flush()
        deadline = time.monotonic()+8
        while time.monotonic() < deadline:
            result = messages.get(timeout=8)
            if result.get('id') == sequence:
                return result
        raise AssertionError('RPC did not return')
    def event():
        result = messages.get(timeout=8)
        assert result.get('event') == 'file', result
        return result['data']
    try:
        login = rpc('login', server=f'http://127.0.0.1:{server.server_port}', sk='fixture-only', remember=False)
        assert login['result']['authenticated']
        assert 'fixture-only' not in json.dumps(login)
        assert rpc('state')['result']['devices'][0]['is_local']
        assert not rpc('more_sessions', cursor='1|last', through='2|older')['result']['has_more']
        for _ in range(2):
            rows = rpc('conversation', agent='fixture-agent')['result']['rows']
            assert [row['text'] for row in rows] == ['hello','world']
        source = pathlib.Path(directory)/'note.md'; source.write_text('# Before\n')
        baseline = len(requests)
        assert rpc('open_file', id='preview', device='fixture', path=str(source))['result']['local']
        first = event(); assert first['text'] == '# Before' and first['local']
        source.write_text('# After\n')
        second = event(); assert second['text'] == '# After' and second['sha256'] != first['sha256']
        target = pathlib.Path(directory)/'saved.md'
        assert rpc('save_file', id='preview', destination=str(target))['result']['ok']
        assert target.read_bytes() == source.read_bytes()
        assert rpc('directory', device='fixture', path=directory)['result']['path'] == str(pathlib.Path(directory).resolve())
        assert len(requests) == baseline, 'Local file access must not create network traffic'
        resolved = rpc('resolve_link', href='./note.md#L2', base=directory)['result']
        assert pathlib.Path(resolved['path']).resolve() == source.resolve() and resolved['line'] == 2
        assert 'error' in rpc('request', path='https://example.invalid/')
        assert rpc('close_file', id='preview')['result']['ok']
        assert 'error' in rpc('save_file', id='preview', destination=str(target))
        assert 'error' in rpc('web_server', server='https://example.com/not-an-origin')
        assert rpc('state')['result']['devices'][0]['is_local'], 'Invalid settings must preserve the connection'
        assert rpc('web_server', server='https://self-hosted.example.com/')['result']['server'] == 'https://self-hosted.example.com'
        assert 'error' in rpc('state'), 'Switching servers must clear the old account'
        settings=rpc('web_settings')['result']
        assert settings['server']=='https://self-hosted.example.com' and settings['cookie'] is None
        saved=json.loads((pathlib.Path(directory)/'Library/Application Support/Relay/preferences.json').read_text())
        assert saved['server']=='https://self-hosted.example.com'
        print(json.dumps({'rpc':True,'credential_isolation':True,'local_file_no_network':True,
                          'watch_updates':True,'download_original':True,'directory':True,'close_releases_handle':True}))
    finally:
        process.stdin.close()
        process.wait(timeout=10)
server.shutdown()
