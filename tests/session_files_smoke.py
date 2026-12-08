"""Session file references and directory previews using a real Go daemon and Java API."""
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client, Server, binary
from test_relay import TOKEN
from playwright.sync_api import expect, sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp);project=root/'project';docs=project/'docs';docs.mkdir(parents=True)
        (docs/'note.md').write_text('# Directory preview\n\n[Source](../main.py#L3)\n')
        (project/'main.py').write_text('first\nsecond\nthird\n')
        (project/'config.json').write_text('{"ready":true}')
        (project/'empty').mkdir()
        (project/'many').mkdir()
        for i in range(205):(project/'many'/f'file-{i:03}.txt').write_text(str(i))
        (project/'many'/'中文 <img>.md').write_text('# safe')
        server=Server(('127.0.0.1',0),root/'server',TOKEN);base='http://127.0.0.1:'+str(server.server_port);client=Client(base,TOKEN)
        env=dict(os.environ,AM_CONFIG_DIR=str(root/'config'),CODEX_HOME=str(root/'codex'),CLAUDE_CONFIG_DIR=str(root/'claude'))
        daemon=subprocess.Popen([binary(),'--server',base,'--token',TOKEN,'daemon','run','--virtual-device','--name','Preview Mac','--root',str(project),'--state-dir',str(root/'state'),'--interval','0.1'],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        try:
            deadline=time.monotonic()+25
            while not (root/'state'/'identity.json').exists():
                assert time.monotonic()<deadline;time.sleep(.1)
            identity=json.loads((root/'state'/'identity.json').read_text());device=Client(base,identity['token'])
            message={'id':'file-references','role':'assistant','content':'[目录](docs)\n\n[说明](docs/note.md)\n\n检查 `main.py:3` 和 `docs/note.md`。\n\n请打开 config.json 查看。\n\n[网页](https://example.test/docs/no.md)\n\n`git status`','created_at':time.time()}
            device.request('POST','/api/device/poll',{'sessions':[{'kind':'codex','session_id':'preview-files','name':'Files demo','cwd':str(project),'updated_at':time.time(),'messages':[message]}]})
            with sync_playwright() as p:
                for name in ('chromium','webkit'):
                    browser=getattr(p,name).launch(**({'channel':'chrome'} if name=='chromium' else {}))
                    context=browser.new_context(viewport={'width':1440,'height':1000} if name=='chromium' else {'width':390,'height':844},accept_downloads=True,**({'is_mobile':True,'has_touch':True} if name=='webkit' else {}))
                    page=context.new_page();errors=[];jobs=[]
                    page.on('pageerror',lambda error:errors.append(str(error)))
                    page.on('request',lambda r:jobs.append(r.post_data_json) if r.method=='POST' and r.url==base+'/api/jobs' else None)
                    page.goto(base);server.browser_login(page)
                    expect(page.locator('#session-files')).to_be_visible(timeout=20000)
                    expect(page.locator('#messages a[data-file-link]')).to_have_count(4)
                    page.locator('#session-files').click()
                    expect(page.locator('#file-preview-name')).to_have_text('会话文件')
                    rows=page.locator('#file-preview-content [data-file-link]')
                    expect(rows).to_have_count(5)
                    assert 'git status' not in page.locator('#file-preview-content').inner_text()
                    assert 'no.md' not in page.locator('#file-preview-content').inner_text()
                    assert not jobs,'Listing references must not read files'
                    shots=Path('.local/session-files');shots.mkdir(exist_ok=True)
                    page.screenshot(path=str(shots/(name+'-references.png')))
                    rows.filter(has_text='main.py').click()
                    expect(page.locator('#file-preview-content .highlighted')).to_have_text('third',timeout=15000)
                    with page.expect_download() as downloaded:page.locator('#download-file-preview').click()
                    assert Path(downloaded.value.path()).read_bytes()==(project/'main.py').read_bytes()
                    page.locator('#preview-back').click()
                    expect(page.locator('#file-preview-name')).to_have_text('会话文件')
                    page.locator('#file-preview-content [data-file-link]').first.click()
                    expect(page.locator('#file-preview-info')).to_have_text('5 项',timeout=15000)
                    expect(page.locator('#download-file-preview')).to_be_disabled()
                    expect(page.locator('#share-file-preview')).to_be_disabled()
                    entries=page.locator('#file-preview-content .file-browser-entry')
                    assert entries.first.inner_text().strip()=='docs'
                    page.screenshot(path=str(shots/(name+'-directory.png')))
                    entries.filter(has_text='docs').click()
                    expect(page.locator('#file-preview-info')).to_have_text('1 项',timeout=15000)
                    page.locator('#file-preview-content [data-file-link]').filter(has_text='note.md').click()
                    expect(page.locator('#file-preview-content h1')).to_have_text('Directory preview',timeout=15000)
                    page.locator('#preview-parent').click()
                    expect(page.locator('#file-preview-name')).to_have_text('docs')
                    page.locator('#preview-parent').click()
                    expect(page.locator('#file-preview-name')).to_have_text('project')
                    page.locator('#file-preview-content [data-file-link]').filter(has_text='empty').click()
                    expect(page.locator('#file-preview-content')).to_have_text('此目录为空。',timeout=15000)
                    page.locator('#preview-parent').click()
                    page.locator('#file-preview-content [data-file-link]').filter(has_text='many').click()
                    expect(page.locator('#file-preview-info')).to_have_text('200 项 · 还有更多',timeout=15000)
                    page.locator('[data-directory-more]').click()
                    expect(page.locator('#file-preview-info')).to_have_text('206 项',timeout=15000)
                    expect(page.locator('#file-preview-content .file-browser-entry')).to_have_count(206)
                    assert page.locator('#file-preview-content img').count()==0
                    # Refresh picks up filesystem changes, with no new model job.
                    (project/'many'/'new.txt').write_text('new')
                    page.locator('#preview-refresh').click()
                    expect(page.locator('#file-preview-info')).to_have_text('200 项 · 还有更多',timeout=15000)
                    page.locator('[data-directory-more]').click()
                    expect(page.locator('#file-preview-info')).to_have_text('207 项',timeout=15000)
                    (project/'many'/'new.txt').unlink()
                    page.locator('#close-file-preview').click()
                    assert not page.locator('.conversation').evaluate('(el)=>el.inert')
                    # A link without a trailing slash is detected as a directory by the device.
                    page.locator('#messages a').filter(has_text='目录').click()
                    expect(page.locator('#file-preview-info')).to_have_text('1 项',timeout=15000)
                    page.locator('#close-file-preview').click()
                    # Native Mac wrapper rejects a directory as a non-regular file before a cloud read.
                    page.evaluate("()=>{cachedPreviewFile=async preview=>{preview.nativeError='本机读取失败：只能预览普通文件';return null;};}")
                    page.locator('#messages a').filter(has_text='目录').click()
                    expect(page.locator('#file-preview-info')).to_have_text('1 项',timeout=15000)
                    page.locator('#close-file-preview').click()
                    page.locator('#conversation-meta').click()
                    expect(page.locator('#file-preview-info')).to_have_text('5 项',timeout=15000)
                    assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
                    if name=='webkit':assert page.locator('#file-preview').bounding_box()['width']==390
                    assert all(j['kind'] in ('file_read','directory_list') for j in jobs)
                    assert not errors,errors
                    print(name+': references, deduplication, download, directories, pagination, refresh, native fallback and navigation passed',flush=True)
                    context.close();browser.close()
        finally:
            daemon.terminate()
            try:daemon.wait(timeout=15)
            except subprocess.TimeoutExpired:daemon.kill();daemon.wait()
            daemon.stderr.close();server.close()


if __name__=='__main__':main()
