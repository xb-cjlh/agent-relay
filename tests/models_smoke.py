"""Model selection across create, continue, refresh and device/Agent changes."""
import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client, Server
from test_relay import TOKEN
from playwright.sync_api import expect, sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        server = Server(('127.0.0.1', 0), root / 'data', TOKEN)
        base = 'http://127.0.0.1:' + str(server.server_port)
        client = Client(base, TOKEN)
        try:
            capabilities = {'codex': True, 'claude': True, 'unlimited_tasks': True,
                            'writable': True, 'codex_permissions': True, 'claude_permissions': True,
                            'model_selection': True, 'image_input': True, 'file_input': True,
                            'models': {'codex': [{'id': 'codex-one', 'name': 'Codex One'},
                                                 {'id': 'codex-two', 'name': 'Long Codex Model Name <img src=x onerror=window.injected=1>'}],
                                       'claude': [{'id': 'opus', 'name': 'Opus'}, {'id': 'sonnet', 'name': 'Sonnet'}]}}
            identity = client.request('POST', '/api/register', {'name': 'work', 'platform': 'test', 'roots': [], 'capabilities': capabilities})
            device = Client(base, identity['token'])
            old = client.request('POST', '/api/register', {'name': 'older', 'platform': 'test', 'roots': [], 'capabilities': {'codex': True, 'unlimited_tasks': True}})
            older = client.request('POST', '/api/agents', {'device': old['id'], 'kind': 'codex', 'name': 'older', 'cwd': '/tmp'})
            with sync_playwright() as p:
                for name, engine in [('Chromium', p.chromium), ('WebKit', p.webkit)]:
                    chrome = Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
                    browser = engine.launch(**({'executable_path': str(chrome)} if name == 'Chromium' and chrome.exists() else {}))
                    context = browser.new_context(viewport={'width': 1300, 'height': 900} if name == 'Chromium' else {'width': 390, 'height': 844}, **({'is_mobile': True, 'has_touch': True} if name == 'WebKit' else {}))
                    page = context.new_page()
                    errors = []
                    page.on('pageerror', lambda error: errors.append(str(error)))
                    page.add_init_script('window.setInterval=()=>0')
                    page.goto(base)
                    server.browser_login(page)
                    expect(page.locator('#workspace')).to_be_visible()
                    if name == 'WebKit': page.locator('#open-sidebar').click()
                    page.locator('#new-agent').click()
                    page.locator('#agent-device').select_option(identity['id'])
                    expect(page.locator('#agent-model option')).to_have_count(3)
                    page.locator('#agent-kind').select_option('claude')
                    expect(page.locator('#agent-model option[value=opus]')).to_have_count(1)
                    expect(page.locator('#agent-model option[value=codex-one]')).to_have_count(0)
                    page.locator('#agent-kind').select_option('codex')
                    page.locator('#agent-model').select_option('codex-two')
                    page.locator('#agent-cwd').fill('/tmp/models-' + name)
                    page.locator('#agent-form button[type=submit]').click()
                    expect(page.locator('#agent-dialog')).not_to_be_visible()
                    expect(page.locator('#session-model')).to_have_value('codex-two')
                    agent_id = page.evaluate('selected')
                    assert page.locator('#model-control img').count() == 0
                    assert not page.evaluate('window.injected || false')
                    # Selection survives a new authenticated browser with no copied session storage.
                    other = browser.new_context()
                    reader = other.new_page()
                    reader.goto(base)
                    server.browser_login(reader)
                    reader.evaluate('(id)=>selectAgent(id)', agent_id)
                    expect(reader.locator('#session-model')).to_have_value('codex-two')
                    other.close()
                    page.locator('#session-model').select_option('codex-one')
                    expect(page.locator('#session-model')).to_be_enabled()
                    page.locator('#prompt').fill('use selected model')
                    page.locator('#send-button').click()
                    expect(page.locator('#prompt')).to_be_empty()
                    job = next(j for j in client.request('GET', '/api/state')['jobs'] if j['agent_id'] == agent_id)
                    assert job['payload']['model'] == 'codex-one'
                    device.request('POST', '/api/device/poll', {'capacity': 1})
                    page.evaluate('loadConversation()')
                    expect(page.locator('#stop-generation')).to_be_visible()
                    page.locator('#session-model').select_option('codex-two')
                    expect(page.locator('#session-model')).to_be_enabled()
                    assert client.request('GET', '/api/jobs/' + job['id'])['payload']['model'] == 'codex-one'
                    for width in [390, 320]:
                        page.set_viewport_size({'width': width, 'height': 460})
                        for selector in ['#model-control', '#permission-control', '#attach-image', '#voice-input', '#send-button', '#stop-generation']:
                            expect(page.locator(selector)).to_be_in_viewport()
                        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
                    device.request('POST', '/api/device/jobs/' + job['id'] + '/complete', {'status': 'succeeded', 'output': 'done'})
                    page.reload()
                    expect(page.locator('#session-model')).to_have_value('codex-two')
                    # Failed writes must restore the saved model and preserve the draft.
                    path = '**/api/agents/' + agent_id + '/settings'
                    page.locator('#prompt').fill('preserve draft')
                    page.route(path, lambda route: route.fulfill(status=503, content_type='application/json', body='{"error":"model save failed"}'))
                    page.locator('#session-model').select_option('codex-one')
                    expect(page.locator('#toast')).to_contain_text('model save failed')
                    expect(page.locator('#session-model')).to_have_value('codex-two')
                    expect(page.locator('#prompt')).to_have_value('preserve draft')
                    page.unroute(path)
                    page.locator('#session-model').select_option('')
                    expect(page.locator('#session-model')).to_be_enabled()
                    page.locator('#send-button').click()
                    expect(page.locator('#prompt')).to_be_empty()
                    job = next(j for j in client.request('GET', '/api/state')['jobs'] if j['payload'].get('prompt') == 'preserve draft' and j['agent_id'] == agent_id)
                    assert 'model' not in job['payload']
                    client.request('POST', '/api/jobs/' + job['id'] + '/cancel', {})
                    page.evaluate('(agent)=>{ state.agents.push(agent); selectAgent(agent.id); }', older)
                    expect(page.locator('#session-model')).to_be_disabled()
                    assert not errors, errors
                    context.close()
                    browser.close()
                    print(name + ': model lists, create/resume/default, cross-browser persistence, failures, injection and mobile layout passed', flush=True)
        finally:
            server.close()


if __name__ == '__main__':
    main()
