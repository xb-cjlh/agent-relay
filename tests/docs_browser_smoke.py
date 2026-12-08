"""Check public installation docs, dynamic origin, copying, downloads and mobile."""
import os
import json
import shutil
from pathlib import Path
import sys
import tempfile
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Server
from playwright.sync_api import sync_playwright, expect

with tempfile.TemporaryDirectory() as folder:
    url=os.environ.get('RELAY_DOCS_TEST_URL','')
    server=None
    if not url:
        downloads=Path(folder)/'downloads';desktop=downloads/'desktop/0.3.0';desktop.mkdir(parents=True)
        (desktop/'Relay-0.3.0-universal.dmg').write_bytes(b'mac-download-fixture')
        (downloads/'desktop/current.json').write_text(json.dumps({'version':'0.3.0','url':'/downloads/desktop/0.3.0/Relay-0.3.0-universal.dmg'}))
        # Existing CLI assets are still used to verify the four platform links.
        source=Path(__file__).resolve().parents[1]/'dist/downloads'
        for name in ['current.json',json.loads((source/'current.json').read_text())['version']]:
            if (source/name).is_dir():shutil.copytree(source/name,downloads/name)
            else:shutil.copy2(source/name,downloads/name)
        server=Server(('127.0.0.1',0),Path(folder)/'data','relay-docs-browser-test-token-0001',environment={'RELAY_DOWNLOADS':str(downloads)})
        url='http://127.0.0.1:'+str(server.server_port)
    errors=[]
    try:
        with sync_playwright() as p:
            chrome=Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
            browser=p.chromium.launch(**({'executable_path':str(chrome)} if chrome.is_file() else {}))
            context=browser.new_context(permissions=['clipboard-read','clipboard-write'])
            page=context.new_page()
            page.on('pageerror',lambda e:errors.append(str(e)))
            page.goto(url)
            expect(page.locator('#login a[href="/downloads/mac"]')).to_have_count(0)
            expect(page.locator('#sidebar a[href="/downloads/mac"]')).to_have_count(0)
            page.get_by_role('link',name='安装与使用文档').click()
            expect(page.locator('#download-mac')).to_be_visible()
            expect(page.locator('#mac-download-status')).to_contain_text('v0.3.0')
            with page.expect_download() as download:
                page.locator('#download-mac').click()
            assert download.value.suggested_filename=='Relay-0.3.0-universal.dmg'
            assert download.value.failure() is None
            expect(page.locator('#manual')).to_contain_text('注册登录')
            expect(page.locator('#manual')).to_contain_text('服务端邮件设置')
            expect(page.locator('#contents a')).to_have_count(page.locator('#manual h2').count())
            expect(page.locator('#download-list a')).to_have_count(5)
            expect(page.locator('#agent-instruction')).to_contain_text(url+'/install-agent.md')
            expect(page.locator('#manual')).to_contain_text('daemon status')
            assert 'https://relay.chaojibot.com' not in page.locator('#manual').inner_text() or url=='https://relay.chaojibot.com'
            for path in ('/docs/install.md','/install-agent.md','/install.sh','/skills/agent-bridge/SKILL.md'):
                response=context.request.get(url+path)
                assert response.ok and url in response.text(), path
                assert 'https://relay.chaojibot.com' not in response.text() or url=='https://relay.chaojibot.com', path
            page.locator('#copy-agent').click()
            expect(page.locator('#copy-agent')).to_have_text('已复制')
            assert url+'/install-agent.md' in page.evaluate('navigator.clipboard.readText()')
            page.locator('#manual .copy-code').first.click()
            assert 'codex --version' in page.evaluate('navigator.clipboard.readText()')
            page.set_viewport_size({'width':390,'height':844})
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
            page.locator('#download-mac').scroll_into_view_if_needed()
            expect(page.locator('#download-mac')).to_be_in_viewport()
            if os.environ.get('RELAY_DOCS_SCREENSHOT'):
                page.set_viewport_size({'width':1280,'height':1000})
                page.wait_for_timeout(300)
                page.screenshot(path=os.environ['RELAY_DOCS_SCREENSHOT'],animations='disabled')
            assert not errors,errors
            browser.close()
        print('Docs browser passed: unauthenticated entry, full manual, origin, copy, downloads and mobile.')
    finally:
        if server: server.close()
