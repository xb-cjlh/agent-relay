"""Live state patches in Chromium/WebKit: no repeated state GET, replay, sorting and logout."""
import sys
import tempfile
import time
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client,Server
from test_relay import TOKEN
from playwright.sync_api import expect,sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temporary:
        server=Server(('127.0.0.1',0),Path(temporary)/'data',TOKEN)
        base='http://127.0.0.1:'+str(server.server_port)
        client=Client(base,TOKEN)
        identity=client.request('POST','/api/register',{'name':'state','platform':'fixture','roots':[],'capabilities':{'codex':True,'unlimited_tasks':True}})
        device=Client(base,identity['token'])
        try:
            with sync_playwright() as playwright:
                for name,engine in [('Chromium',playwright.chromium),('WebKit',playwright.webkit)]:
                    stamp=time.time()
                    sessions=[{'kind':'codex','session_id':name+str(i),'name':name+' session '+str(i),'cwd':'/state/'+name,'updated_at':stamp+i/1000,'busy':False,'messages':[]} for i in range(35)]
                    device.request('POST','/api/device/poll',{'sessions':sessions})
                    chrome=Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
                    browser=engine.launch(**({'executable_path':str(chrome)} if name=='Chromium' and chrome.exists() else {}))
                    page=browser.new_page(viewport={'width':1200,'height':850})
                    errors=[];requests=[]
                    page.on('pageerror',lambda error:errors.append(str(error)))
                    page.on('request',lambda request:requests.append(request.url))
                    page.goto(base);server.browser_login(page)
                    page.wait_for_function('() => stateStream?.cursor && state.agents.length === 30')
                    device.request('POST','/api/device/poll',{})
                    page.wait_for_timeout(1200)
                    page.evaluate('window.stateEvents=[];stateStream.source.addEventListener("delta",e=>stateEvents.push(e.data))')
                    requests.clear();page.wait_for_timeout(2200)
                    assert not any('/api/state?' in url for url in requests),requests
                    assert not any('/messages' in url and '/stream' not in url for url in requests),requests
                    assert page.evaluate('() => stateEvents.length')==0
                    selected=page.evaluate('() => selected')
                    client.request('POST','/api/agents/'+selected+'/settings',{'custom_title':'renamed '+name})
                    expect(page.locator('#conversation-title')).to_have_text('renamed '+name)
                    wire=page.evaluate('() => stateEvents.join("\\n")')
                    assert 'renamed '+name in wire and 'session 0' not in wire,wire[:500]
                    # The stream can resume without replacing the subscription scope.
                    page.evaluate('stateStream.pause()')
                    client.request('POST','/api/agents/'+selected+'/settings',{'custom_title':'resumed '+name})
                    page.evaluate('stateStream.resume()')
                    expect(page.locator('#conversation-title')).to_have_text('resumed '+name)
                    # Reordering updates the visible page without retaining its evicted row.
                    newest={'kind':'codex','session_id':name+'new','name':'newest '+name,'cwd':'/state/'+name,'updated_at':time.time()+1,'busy':False,'messages':[]}
                    device.request('POST','/api/device/poll',{'sessions':[newest]})
                    expect(page.locator('#session-list [data-agent]')).to_have_count(30)
                    expect(page.locator('#session-list [data-agent]').first).to_contain_text('newest '+name)
                    page.locator('#load-more-sessions').click()
                    expect(page.locator('#session-list [data-agent]')).to_have_count(36)
                    page.wait_for_function('() => stateStream.key.includes("through=")')
                    # Expired cursors reset cleanly and preserve the requested list range.
                    page.evaluate('stateStream.pause();stateStream.cursor="expired:1";stateStream.resume()')
                    page.wait_for_timeout(1200)
                    expect(page.locator('#session-list [data-agent]')).to_have_count(36)
                    assert page.evaluate('() => new Set(sessionRows.map(a=>a.id)).size')==36
                    if name=='Chromium':
                        page.context.clear_cookies()
                        page.evaluate('stateStream.pause();stateStream.resume()')
                    else:server.database.execute("DELETE FROM auth_sessions WHERE user_id='fixture'")
                    expect(page.locator('#login')).to_be_visible(timeout=15000)
                    assert page.evaluate('() => stateStream === null && conversationStream === null')
                    assert not errors,errors
                    browser.close();print(name+': state SSE, idle, fields, replay, list order, pagination, reset and logout passed',flush=True)
        finally:server.close()

if __name__=='__main__':main()
