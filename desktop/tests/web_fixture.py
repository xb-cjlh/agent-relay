"""Local fixture serving the unmodified hosted UI, never a production account."""
import hashlib
import http.server
import json
import mimetypes
import os
import pathlib
import subprocess
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]

def machine_id():
    output = subprocess.check_output(['/usr/sbin/ioreg', '-rd1', '-c', 'IOPlatformExpertDevice'], text=True)
    hardware = next(s for s in output.splitlines() if '"IOPlatformUUID"' in s).split('=')[1].strip().strip('"')
    return hashlib.sha256(f'relay-machine-v1:{hardware}:{os.getuid()}:physical'.encode()).hexdigest()

class Fixture(http.server.ThreadingHTTPServer):
    def __init__(self, directory, local=True):
        self.requests = []
        self.path = pathlib.Path(directory) / 'note.md'
        self.path.write_text('# Native direct fixture\n\nUses the existing Relay web interface.\n')
        self.device = {'id':'dev_fixture', 'name':'Fixture Mac', 'machine_id':machine_id() if local else 'other-machine',
                       'online':True, 'session_count':1, 'capabilities':{'unlimited_tasks':True, 'codex':True, 'writable':True,
                                                    'conditional_files':True, 'file_watch':True, 'codex_permissions':True}}
        self.agent = {'id':'agent_fixture', 'device_id':'dev_fixture', 'device_name':'Fixture Mac', 'name':'Codex',
                      'kind':'codex', 'cwd':str(self.path.parent), 'title':'Existing Relay interface', 'controllable':True,
                      'last_activity':time.time(), 'updated_at':time.time(), 'preview':'Open the linked document', 'favorite':False}
        super().__init__(('127.0.0.1',0), Handler)
        self.base = f'http://127.0.0.1:{self.server_port}'
    def start(self):
        threading.Thread(target=self.serve_forever, daemon=True).start()
        return self

class Handler(http.server.BaseHTTPRequestHandler):
    def state(self):
        return {'devices':[self.server.device], 'agents':[self.server.agent], 'jobs':[], 'artifacts':[],
                'directories':[{'device_id':'dev_fixture','device_name':'Fixture Mac','cwd':str(self.server.path.parent),'session_count':1,'last_activity':time.time()}],
                'active_directory':{'device_id':'dev_fixture','cwd':str(self.server.path.parent)}, 'has_more':False}
    def messages(self):
        return {'messages':[{'id':'m1','role':'assistant','content':f'Open the [document]({self.server.path}).','created_at':time.time()}],
                'active_jobs':[], 'approvals':[], 'has_more':False}
    def do_GET(self):
        self.server.requests.append(('GET',self.path))
        path = self.path.split('?')[0]
        if path=='/api/auth/session':
            return self.reply({'authenticated':True, 'user':{'id':'fixture','display_name':'Fixture','email':'fixture@example.invalid'}}, cookie=True)
        if path=='/api/state':
            return self.reply(self.state())
        if path=='/api/agents/agent_fixture/messages':
            return self.reply(self.messages())
        if path=='/api/notifications':
            return self.reply({'notifications':[], 'unread_count':0,'has_more':False})
        if path.startswith('/api/'):
            return self.reply({'error':'Unexpected fixture request'},404)
        file = ROOT/'relayctl/static'/({'/':'index.html','/file':'share.html'}.get(path,path.lstrip('/')))
        if not file.is_file():
            self.send_error(404);return
        self.send_response(200)
        self.send_header('Content-Type',mimetypes.guess_type(file.name)[0] or 'application/octet-stream')
        self.end_headers();self.wfile.write(file.read_bytes())
    def do_POST(self):
        self.server.requests.append(('POST',self.path))
        self.rfile.read(int(self.headers.get('Content-Length',0)))
        path=self.path.split('?')[0]
        if path=='/api/state/sync':
            return self.reply({'ops':[{'op':'set','path':[key],'value':value} for key,value in self.state().items()], 'cursor':''})
        if path=='/api/agents/agent_fixture/messages/sync':
            return self.reply({**self.messages(), 'cursor':''})
        self.reply({'error':'No cloud mutation allowed in this fixture'},409)
    def reply(self,data,status=200,cookie=False):
        self.send_response(status);self.send_header('Content-Type','application/json')
        if cookie:self.send_header('Set-Cookie','relay_session='+'f'*43+'; HttpOnly; Path=/; SameSite=Lax')
        self.end_headers();self.wfile.write(json.dumps(data).encode())
    def log_message(self,*args):pass
