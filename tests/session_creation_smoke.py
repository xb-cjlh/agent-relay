"""Creating a session must retain its selection across cached state refreshes."""
import json
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client, Server
from test_relay import TOKEN
from playwright.sync_api import expect, sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temporary:
        server = Server(('127.0.0.1', 0), Path(temporary) / 'data', TOKEN)
        base = 'http://127.0.0.1:' + str(server.server_port)
        client = Client(base, TOKEN)
        try:
            devices = [client.request('POST', '/api/register', {
                'name': name, 'platform': 'fixture', 'roots': [],
                'capabilities': {'codex': True, 'unlimited_tasks': True}
            }) for name in ['work', 'home']]
            with sync_playwright() as p:
                for name, engine in [('Chromium', p.chromium), ('WebKit', p.webkit)]:
                    cwd = '/create-' + name
                    old = client.request('POST', '/api/agents', {
                        'device': devices[0]['id'], 'kind': 'codex', 'name': name + '-old', 'cwd': cwd
                    })
                    chrome = Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
                    browser = engine.launch(**({'executable_path': str(chrome)} if name == 'Chromium' and chrome.exists() else {}))
                    page = browser.new_page(viewport={'width': 1200, 'height': 850})
                    errors = []
                    page.on('pageerror', lambda error: errors.append(str(error)))
                    page.goto(base)
                    server.browser_login(page)
                    page.wait_for_function('()=>stateStream?.source?.readyState===1')
                    page.evaluate('(id)=>selectAgent(id)', old['id'])
                    page.wait_for_function('()=>conversationStream?.source?.readyState===1')
                    # The current query now has an old persisted list that omits the new session.
                    for device, path in [(devices[0], cwd), (devices[0], cwd + '-new'), (devices[1], cwd + '-other-device')]:
                        if device == devices[1]:
                            page.evaluate('(id)=>setDeviceFilter(id)', devices[0]['id'])
                            page.wait_for_function('()=>!refreshing && stateStream?.source?.readyState===1')
                        page.locator('#new-agent').click()
                        page.locator('#agent-device').select_option(device['id'])
                        page.locator('#agent-cwd').fill(path)
                        pending = []
                        page.route('**/api/state/sync?*', lambda route: pending.append(route))
                        with page.expect_response(lambda r: urlsplit(r.url).path == '/api/agents' and r.request.method == 'POST') as response:
                            page.locator('#agent-form button[type=submit]').click()
                        created = response.value.json()
                        expect(page.locator('#agent-dialog')).not_to_be_visible()
                        page.wait_for_timeout(250)
                        assert page.evaluate('selected') == created['id'], 'Cached refresh replaced the newly selected session'
                        expect(page.locator('#session-list [data-agent="' + created['id'] + '"]')).to_have_count(1)
                        expect(page.locator('#thread')).to_be_visible()
                        page.locator('#prompt').fill('draft for the new session')
                        for route in list(pending):
                            if not route.request.failure:
                                route.continue_()
                        page.unroute('**/api/state/sync?*')
                        page.wait_for_function('()=>!refreshing && stateStream?.source?.readyState===1')
                        assert page.evaluate('selected') == created['id'], 'Server reconciliation changed the selected session'
                        expect(page.locator('#session-list [data-agent="' + created['id'] + '"]')).to_have_count(1)
                        expect(page.locator('#prompt')).to_have_value('draft for the new session')
                    assert not errors, errors
                    browser.close()
                    print(name + ': same-directory, new-directory and cross-device creation retain selection, list entry and draft', flush=True)
        finally:
            server.close()


if __name__ == '__main__':
    main()
