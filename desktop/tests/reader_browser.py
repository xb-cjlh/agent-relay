"""Document renderer contract/security tests; all requests use a local fixture server."""
import http.server, pathlib, threading, json
from playwright.sync_api import sync_playwright
ROOT=pathlib.Path(__file__).resolve().parents[2]
class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path=self.path.split('?')[0]
        file=ROOT/'relayctl/static'/path.removeprefix('/') if path.startswith('/vendor/') or path=='/math.js' else ROOT/'desktop/reader'/({'/reader':'index.html'}.get(path,path.removeprefix('/')))
        if not file.is_file():self.send_error(404);return
        data=file.read_bytes()
        if file.suffix in ('.html','.js'):data=data.replace(b'relay://localhost',f'http://127.0.0.1:{self.server.server_port}'.encode())
        self.send_response(200);self.send_header('Content-Type','text/javascript' if file.suffix in ('.js','.mjs') else 'text/css' if file.suffix=='.css' else 'text/html');self.end_headers();self.wfile.write(data)
    def log_message(self,*args):pass
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Fixture);threading.Thread(target=server.serve_forever,daemon=True).start()
with sync_playwright() as p:
    browser=p.chromium.launch(headless=True, **({"channel":"chrome"} if pathlib.Path("/Applications/Google Chrome.app").exists() else {}))
    page=browser.new_page(viewport={'width':850,'height':600})
    errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
    page.add_init_script('window.events=[];window.ipc={postMessage:s=>window.events.push(JSON.parse(s))}')
    page.goto(f'http://127.0.0.1:{server.server_port}/reader')
    data={'kind':'conversation','agent':'one','agent_kind':'codex','rows':[{'key':'u','role':'user','text':'hello'},{'key':'a','role':'assistant','text':'$E=mc^2$\n\n```mermaid\nflowchart LR\n A-->B\n```\n\n[open](./file.md#L2)','files':[{'id':'att_123','name':'file.txt'}]}]}
    page.evaluate('v=>relayUpdate(v)',data);page.wait_for_selector('.katex');page.wait_for_selector('.diagram svg')
    page.evaluate('window.oldNode=document.querySelector("article")');page.evaluate('v=>relayUpdate(v)',data)
    assert page.locator('article').count()==2 and page.evaluate('oldNode===document.querySelector("article")')
    page.locator('a',has_text='open').click();assert page.evaluate('events.at(-1).href')=='./file.md#L2'
    page.locator('[data-file]').click();assert page.evaluate('events.at(-1).id')=='att_123'
    page.locator('[data-share]').click();assert page.evaluate('events.at(-1).type')=='share'
    html="<h1 id='ok'>HTML</h1><script>document.body.dataset.executed='yes';try { parent.ipc.postMessage('bad'); } catch(e) { document.body.dataset.isolated='yes'; } fetch('https://example.invalid').then(()=>document.body.dataset.network='bad').catch(()=>document.body.dataset.network='blocked');</script>"
    page.evaluate('text=>relayUpdate({kind:"html",text})',html)
    frame=page.frame_locator('iframe');frame.locator('#ok').wait_for()
    assert frame.locator('body').get_attribute('data-executed')=='yes'
    assert frame.locator('body').get_attribute('data-isolated')=='yes'
    page.wait_for_function("document.querySelector('iframe') !== null")
    assert frame.locator('body').get_attribute('data-network')=='blocked'
    assert not errors,errors
    print(json.dumps({'markdown':True,'formula':True,'mermaid':True,'stable_message_nodes':True,'native_link_actions':True,'inline_html_scripts':True,'html_isolation':True,'html_network_blocked':True}))
    browser.close()
server.shutdown()
