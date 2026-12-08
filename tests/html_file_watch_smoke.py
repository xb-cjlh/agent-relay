"""Directory-opened HTML previews, changing source bytes and visible cache verification."""
import json
import hashlib
import os
import secrets
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client,Server,binary
from test_relay import TOKEN
from oss_support import OssFixture
from playwright.sync_api import sync_playwright,expect


def main():
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp);project=root/'project';project.mkdir();document=project/'progress.html'
        def write(version,code=1):document.write_text(f'''<!doctype html><html><head><style>h1 {{color:rgb({version+10},20,30)}}</style></head><body>
<h1 id="progress">Progress {version}</h1><input id="draft" value="default"><details id="details"><summary>Details</summary>Keep open</details>
<button id="counter">0</button><script>window.boots=(window.boots||0)+1;let count=0;document.querySelector('#counter').addEventListener('click',()=>document.querySelector('#counter').textContent=count+={code});</script>
{''.join('<p>Long content line '+str(i)+'</p>' for i in range(80))}</body></html>''')
        write(0)
        oss=OssFixture();server=Server(('127.0.0.1',0),root/'data',TOKEN,environment=oss.environment())
        base='http://127.0.0.1:'+str(server.server_port);client=Client(base,TOKEN)
        daemon=subprocess.Popen([binary(),'--server',base,'--token',TOKEN,'daemon','run','--virtual-device','--name','html-watch','--state-dir',str(root/'identity')],env=dict(os.environ,AM_CONFIG_DIR=str(root/'config'),CODEX_HOME=str(root/'codex'),CLAUDE_CONFIG_DIR=str(root/'claude')),stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        try:
            deadline=time.monotonic()+20
            while not (root/'identity/identity.json').exists():
                assert time.monotonic()<deadline;time.sleep(.05)
            identity=json.loads((root/'identity/identity.json').read_text());device=Client(base,identity['token'])
            device.request('POST','/api/device/poll',{'sessions':[{'kind':'codex','session_id':'html-watch','name':'HTML watch','cwd':str(project),'updated_at':time.time(),'messages':[{'id':'html-link','role':'assistant','content':'[Progress](progress.html)','created_at':time.time()}]}]})
            with sync_playwright() as p:
                for name in ('chromium','webkit'):
                    print(name+': testing live HTML, text and Markdown updates',flush=True)
                    write(0)
                    browser=getattr(p,name).launch(**({'channel':'chrome'} if name=='chromium' else {}))
                    context=browser.new_context(viewport={'width':1400,'height':900} if name=='chromium' else {'width':390,'height':844},**({'is_mobile':True,'has_touch':True} if name=='webkit' else {}))
                    page=context.new_page();errors=[]
                    page.on('pageerror',lambda e:errors.append(str(e)))
                    cookie=secrets.token_urlsafe(32)
                    server.database.execute("INSERT INTO auth_sessions(token_hash,user_id,expires_at) VALUES(?,'fixture',4102444800)",(hashlib.sha256(cookie.encode()).hexdigest(),))
                    context.add_cookies([{'name':'relay_session','value':cookie,'url':base,'httpOnly':True,'sameSite':'Lax'}])
                    page.goto(base,wait_until='domcontentloaded')
                    page.locator('#conversation-meta').click()
                    page.locator('#file-preview-content [data-file-link]').filter(has_text='progress.html').click()
                    heading=page.frame_locator('.html-file-frame').locator('h1')
                    expect(heading).to_have_text('Progress 0',timeout=15000)
                    page.evaluate("window.existingPreviewFrame=document.querySelector('.html-file-frame')")
                    frame=page.frame_locator('.html-file-frame')
                    frame.locator('#counter').click();expect(frame.locator('#counter')).to_have_text('1')
                    frame.locator('#details summary').click()
                    frame.locator('#draft').fill('keep my draft')
                    frame.locator('#draft').evaluate('(input)=>{input.setSelectionRange(5,7);window.headingNode=document.querySelector("h1");window.scrollTo(0,400)}')
                    before_scroll=frame.locator('body').evaluate('()=>scrollY')
                    page.wait_for_function('()=>filePreview?.watchExpiresAt>Date.now()')
                    expect(page.locator('#file-preview-info')).to_contain_text('校验于')
                    for version in range(1,4):
                        write(version)
                        expect(heading).to_have_text(f'Progress {version}',timeout=7000)
                        assert page.evaluate("window.existingPreviewFrame===document.querySelector('.html-file-frame')")
                        assert frame.locator('h1').evaluate('(h)=>h===window.headingNode')
                        expect(frame.locator('#draft')).to_have_value('keep my draft')
                        expect(frame.locator('#details')).to_have_attribute('open','')
                        assert frame.locator('body').evaluate('()=>window.boots')==1
                        assert frame.locator('body').evaluate('()=>scrollY')==before_scroll
                        assert frame.locator('#draft').evaluate('(e)=>[e.selectionStart,e.selectionEnd]')==[5,7]
                    frame.locator('#counter').click();expect(frame.locator('#counter')).to_have_text('2')
                    frame.locator('#draft').focus()
                    frame.locator('#draft').evaluate('(input)=>{input.setSelectionRange(5,7);scrollTo(0,400)}')
                    write(4,10)
                    expect(heading).to_have_text('Progress 4',timeout=7000)
                    expect(frame.locator('#draft')).to_have_value('keep my draft')
                    expect(frame.locator('#details')).to_have_attribute('open','')
                    assert frame.locator('body').evaluate('()=>scrollY')==400
                    if name=='chromium':expect(frame.locator('#draft')).to_be_focused()
                    assert frame.locator('#draft').evaluate('(e)=>[e.selectionStart,e.selectionEnd]')==[5,7]
                    expect(frame.locator('#counter')).to_have_text('0')
                    frame.locator('#counter').click();expect(frame.locator('#counter')).to_have_text('10')
                    expect(page.locator('#file-preview-info')).to_contain_text('校验于')
                    # The bytes and HTML runtime stay intact while metadata confirms unchanged content.
                    page.evaluate("window.existingPreviewFrame=document.querySelector('.html-file-frame')")
                    before=len([r for r in oss.requests if r['method']=='GET'])
                    checked=page.evaluate('filePreview.entry.checkedAt')
                    page.evaluate('fetchFilePreview(filePreview)')
                    assert page.evaluate('filePreview.entry.checkedAt')>checked
                    expect(page.locator('#file-preview-info')).to_contain_text('已校验')
                    expect(page.locator('#file-preview-info')).to_contain_text('校验于')
                    assert page.evaluate("window.existingPreviewFrame===document.querySelector('.html-file-frame')")
                    assert len([r for r in oss.requests if r['method']=='GET'])==before
                    # Reopening cached HTML must show verification when the server replies with the same ID.
                    page.locator('#close-file-preview').click()
                    page.locator('#conversation-meta').click()
                    page.locator('#file-preview-content [data-file-link]').filter(has_text='progress.html').click()
                    expect(heading).to_have_text('Progress 4',timeout=15000)
                    expect(page.locator('#file-preview-info')).to_contain_text('已校验',timeout=7000)
                    expect(page.locator('#file-preview-info')).to_contain_text('校验于')
                    assert '最近校验：' in page.locator('#file-preview-info').get_attribute('title')
                    assert len([r for r in oss.requests if r['method']=='GET'])==before
                    write(5,10)
                    expect(heading).to_have_text('Progress 5',timeout=7000)
                    assert frame.locator('body').evaluate('()=>window.boots')==1
                    # Text and Markdown also keep their DOM, selection and position.
                    plain=project/'sample.txt'
                    lines=['line '+str(i) for i in range(200)];plain.write_text('\n'.join(lines))
                    page.evaluate('(path)=>openFilePreview({deviceId:filePreview.deviceId,path})',str(plain))
                    expect(page.locator('#file-preview-content .file-source-line')).to_have_count(200,timeout=15000)
                    page.evaluate('''()=>{const node=document.querySelector('[data-line="30"]');window.keptTextNode=node;getSelection().selectAllChildren(node);document.querySelector('#file-preview-content').scrollTop=300}''')
                    scroll=page.locator('#file-preview-content').evaluate('(e)=>e.scrollTop')
                    lines[-1]='updated tail';plain.write_text('\n'.join(lines))
                    expect(page.locator('#file-preview-content [data-line="200"]')).to_have_text('updated tail',timeout=7000)
                    assert page.evaluate('window.keptTextNode===document.querySelector(\'[data-line="30"]\')')
                    assert page.evaluate('getSelection().toString()')=='line 29'
                    assert page.locator('#file-preview-content').evaluate('(e)=>e.scrollTop')==scroll
                    markdown=project/'note.md'
                    source='# Keep this heading\n\nKeep this selection.\n\n```mermaid\nflowchart LR\n A-->B\n```\n\n$$x^2$$\n\n'+'\n\n'.join('Paragraph '+str(i) for i in range(60))+'\n\nTail 0'
                    markdown.write_text(source)
                    page.evaluate('(path)=>openFilePreview({deviceId:filePreview.deviceId,path})',str(markdown))
                    diagram=page.locator('#file-preview-content iframe[data-mermaid-frame]')
                    expect(diagram).to_have_count(1,timeout=30000)
                    page.wait_for_function("()=>document.querySelector('#file-preview-content [data-diagram-rendered]')")
                    expect(page.locator('#file-preview-content .katex')).to_have_count(1)
                    page.evaluate('''()=>{const p=document.querySelector('.file-markdown p');window.keptParagraph=p;window.keptDiagram=document.querySelector('#file-preview-content iframe');window.keptMath=document.querySelector('#file-preview-content .katex');getSelection().selectAllChildren(p);document.querySelector('.mermaid-source').open=true;document.querySelector('#file-preview-content').scrollTop=300}''')
                    scroll=page.locator('#file-preview-content').evaluate('(e)=>e.scrollTop')
                    markdown.write_text(source.replace('Tail 0','Tail 1'))
                    expect(page.locator('#file-preview-content .message-body > p').last).to_have_text('Tail 1',timeout=7000)
                    assert page.evaluate('window.keptParagraph===document.querySelector(\'.file-markdown p\')')
                    assert page.evaluate('window.keptDiagram===document.querySelector(\'#file-preview-content iframe\')')
                    assert page.evaluate('window.keptMath===document.querySelector(\'#file-preview-content .katex\')')
                    assert page.evaluate('getSelection().toString()')=='Keep this selection.'
                    assert page.locator('#file-preview-content .mermaid-source').evaluate('(e)=>e.open')
                    assert page.locator('#file-preview-content').evaluate('(e)=>e.scrollTop')==scroll
                    # A successful past check must not label an offline source as current.
                    page.evaluate("()=>{state.devices.find(d=>d.id===filePreview.deviceId).online=false;showFilePreviewCheck(filePreview);}")
                    assert '设备离线，显示缓存' in page.locator('#file-preview-info').inner_text()
                    assert not errors,errors
                    print(name+': HTML changes preserve iframe, DOM nodes, input/selection, details, scroll and event handlers; changed scripts restart safely; unchanged checks avoid downloads',flush=True)
                    context.close();browser.close()
        finally:
            daemon.terminate()
            try:daemon.wait(timeout=15)
            except subprocess.TimeoutExpired:daemon.kill();daemon.wait()
            daemon.stderr.close();server.close();oss.close()


if __name__=='__main__':main()
