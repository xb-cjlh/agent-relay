"""Explicit 1 GiB end-to-end test using disk-backed loopback OSS, never cloud."""
import hashlib,http.server,json,os,subprocess,sys,tempfile,threading,time
from email.utils import formatdate
from pathlib import Path
from urllib.parse import unquote,urlsplit
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Server,Client,binary
from test_relay import TOKEN
from playwright.sync_api import sync_playwright,expect

class StreamingOss:
 def __init__(self,root):
  fixture=self;self.root=root;self.objects={};self.credential_leaks=[]
  class Handler(http.server.BaseHTTPRequestHandler):
   def log_message(self,*args):pass
   def key(self):return unquote(urlsplit(self.path).path)
   def cors(self):
    self.send_header('Access-Control-Allow-Origin',self.headers.get('Origin','*'))
    self.send_header('Access-Control-Allow-Methods','PUT, GET, HEAD')
    self.send_header('Access-Control-Allow-Headers',self.headers.get('Access-Control-Request-Headers','*'))
   def do_OPTIONS(self):self.send_response(204);self.cors();self.end_headers()
   def do_PUT(self):
    if self.headers.get('Cookie') or self.headers.get('Authorization'):fixture.credential_leaks.append(True)
    remaining=int(self.headers['Content-Length']);size=remaining;path=root/'oss-object';sha=hashlib.sha256();md5=hashlib.md5()
    with path.open('wb') as out:
     while remaining:
      data=self.rfile.read(min(1024*1024,remaining))
      if not data:return
      sha.update(data);md5.update(data);out.write(data);remaining-=len(data)
    assert sha.hexdigest()==self.headers['x-oss-meta-sha256']
    fixture.objects[self.key()]={'path':path,'size':size,'etag':md5.hexdigest(),'headers':{k:v for k,v in self.headers.items() if k.lower().startswith('x-oss-meta-') or k.lower()=='content-type'}}
    self.send_response(200);self.cors();self.send_header('Content-Length','0');self.end_headers()
   def get(self):
    value=fixture.objects.get(self.key())
    if value is None:self.send_error(404);return
    self.send_response(200);self.cors();self.send_header('Content-Length',str(value['size']));self.send_header('ETag','"'+value['etag']+'"');self.send_header('Last-Modified',formatdate(usegmt=True))
    for k,v in value['headers'].items():self.send_header(k,v)
    self.end_headers()
    if self.command=='GET':
     if self.headers.get('Cookie') or self.headers.get('Authorization'):fixture.credential_leaks.append(True)
     with value['path'].open('rb') as source:
      while True:
       data=source.read(128*1024)
       if not data:break
       self.wfile.write(data)
   do_GET=get
   do_HEAD=get
  self.server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler)
  self.thread=threading.Thread(target=self.server.serve_forever,daemon=True);self.thread.start()
  self.url='http://127.0.0.1:'+str(self.server.server_port)
 def environment(self):return {'RELAY_OSS_ENDPOINT':self.url,'RELAY_OSS_UPLOAD_ENDPOINT':self.url,'RELAY_OSS_REGION':'cn-hangzhou','RELAY_OSS_BUCKET':'fixture','RELAY_OSS_ACCESS_KEY_ID':'fixture-key','RELAY_OSS_ACCESS_KEY_SECRET':'fixture-secret','RELAY_OSS_PREFIX':'large-fixture/'}
 def close(self):self.server.shutdown();self.server.server_close();self.thread.join()


def main():
 with tempfile.TemporaryDirectory() as folder:
  root=Path(folder);oss=StreamingOss(root);server=Server(('127.0.0.1',0),root/'server',TOKEN,environment=oss.environment());daemon=None
  try:
   base='http://127.0.0.1:'+str(server.server_port);client=Client(base,TOKEN)
   src=root/'one-gib.bin'
   with src.open('wb') as f:f.truncate(1024**3)
   bindir=root/'bin';bindir.mkdir();cwd=root/'project';cwd.mkdir()
   script=bindir/'codex';script.write_text('''#!'''+sys.executable+'''
import sys,json,hashlib
from pathlib import Path
if 'app-server' in sys.argv:sys.exit(1)
s=sys.stdin.read();refs=json.loads(s.split('[Relay attachments]\\n')[1].split('\\n[/Relay attachments]')[0])
f=Path(refs[0]['path']);sha=hashlib.sha256()
with f.open('rb') as source:
 while True:
  data=source.read(128*1024)
  if not data:break
  sha.update(data)
print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'Received '+str(f.stat().st_size)+' bytes; SHA256 '+sha.hexdigest()}}))
''');script.chmod(0o755)
   env={**os.environ,'PATH':str(bindir)+os.pathsep+os.environ['PATH'],'AM_CONFIG_DIR':str(root/'config'),'CODEX_HOME':str(root/'codex'),'CLAUDE_CONFIG_DIR':str(root/'claude')}
   daemon=subprocess.Popen([binary(),'--server',base,'--token',TOKEN,'daemon','run','--name','large-fixture','--interval','0.2'],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   deadline=time.monotonic()+15
   while not client.request('GET','/api/state')['devices']:
    assert time.monotonic()<deadline;time.sleep(.1)
   device=client.request('GET','/api/state')['devices'][0]
   assert device['capabilities']['max_attachment_bytes']==1024**3
   agent=client.request('POST','/api/agents',{'device':device['id'],'kind':'codex','name':'Large attachment','cwd':str(cwd)})
   with sync_playwright() as p:
    browser=p.chromium.launch(executable_path='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome');context=browser.new_context();page=context.new_page();errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
    # Enforce the bounded worker reads too, rather than relying on code inspection.
    def worker(route):
     response=route.fetch();prefix="const originalRead=Blob.prototype.arrayBuffer;Blob.prototype.arrayBuffer=function(){if(this.size>4*1024*1024)throw Error('unbounded read');return originalRead.call(this);};\n"
     route.fulfill(response=response,body=prefix+response.text())
    context.route('**/file-hash-worker.js',worker)
    page.goto(base);server.browser_login(page);page.wait_for_function('id=>state.agents.some(a=>a.id===id)',arg=agent['id']);page.evaluate('id=>selectAgent(id)',agent['id'])
    expect(page.locator('#image-input')).to_be_enabled()
    page.evaluate('window.uiTicks=0;setInterval(()=>uiTicks++,10)')
    start=time.monotonic();page.locator('#image-input').set_input_files(str(src))
    try:expect(page.locator('#attachment-upload-status')).to_be_visible()
    except Exception:
     print('upload diagnostics',page.locator('#toast').inner_text(),errors,flush=True);raise
    expect(page.locator('#attachment-list .file-attachment')).to_have_count(1,timeout=240000)
    assert page.evaluate('uiTicks')>10
    uploaded=next(iter(oss.objects.values()));assert uploaded['size']==1024**3
    print('1 GiB browser hashing and OSS PUT passed in %.1fs'%(time.monotonic()-start),flush=True)
    page.locator('#prompt').fill('Read attachment');page.locator('#send-button').click()
    expect(page.locator('#messages')).to_contain_text('Received 1073741824 bytes',timeout=90000)
    assert not errors,errors
    assert not oss.credential_leaks
    print('1 GiB received and verified by the device; no storage credentials forwarded',flush=True)
    context.close();browser.close()
  finally:
   if daemon:daemon.terminate();daemon.communicate(timeout=10)
   server.close();oss.close()

if __name__=='__main__':main()
