"""Real browser SSE updates, replay, session switching, and no message polling."""
import json
import sys
import tempfile
import time
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client,Server
from test_relay import TOKEN
from playwright.sync_api import expect,sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temp:
        server=Server(('127.0.0.1',0),Path(temp)/'data',TOKEN)
        base='http://127.0.0.1:'+str(server.server_port)
        client=Client(base,TOKEN)
        identity=client.request('POST','/api/register',{'name':'sse','platform':'fixture','roots':[],'capabilities':{'codex':True,'unlimited_tasks':True}})
        device=Client(base,identity['token'])
        try:
            with sync_playwright() as playwright:
                for name,engine in [('Chromium',playwright.chromium),('WebKit',playwright.webkit)]:
                    prefix='past message content '*200
                    session={'kind':'codex','session_id':name,'name':name,'cwd':'/sse/'+name,'updated_at':time.time(),'busy':False,'messages':[{'id':name+'-one','role':'assistant','content':prefix,'created_at':time.time()}]}
                    device.request('POST','/api/device/poll',{'sessions':[session]})
                    agent=next(a for a in client.request('GET','/api/state')['agents'] if a['session_id']==name)
                    other=client.request('POST','/api/agents',{'device':identity['id'],'kind':'codex','name':name+'-other','cwd':'/sse/'+name})
                    chrome=Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
                    browser=engine.launch(**({'executable_path':str(chrome)} if name=='Chromium' and chrome.exists() else {}))
                    page=browser.new_page(viewport={'width':1200,'height':850})
                    errors=[];requests=[]
                    page.on('pageerror',lambda error:errors.append(str(error)))
                    page.on('request',lambda request:requests.append(request.url))
                    page.goto(base);server.browser_login(page)
                    page.wait_for_function('() => signedIn && state.agents.length > 0')
                    page.evaluate('(id)=>selectAgent(id)',agent['id'])
                    expect(page.locator('#messages')).to_contain_text(prefix)
                    expect(page.locator('#connection-label')).to_have_text('已连接')
                    expect(page.locator('#conversation-status')).to_have_text('在线')
                    page.evaluate('window.sseEvents=[];conversationStream.source.addEventListener("delta",event=>sseEvents.push(event.data))')
                    requests.clear()
                    page.wait_for_timeout(2200)
                    assert not [url for url in requests if '/messages' in url and '/stream' not in url],requests
                    assert not any('/api/state?' in url for url in requests),requests
                    session['messages'][0]['content']=prefix+' appended🙂'
                    device.request('POST','/api/device/poll',{'sessions':[session]})
                    expect(page.locator('#messages')).to_contain_text('appended🙂')
                    wire=page.evaluate('() => sseEvents.join("\\n")')
                    assert prefix not in wire and 'appended' in wire,wire[:500]
                    page.evaluate('conversationStream.pause()')
                    session['messages'][0]['content']=prefix+' appended🙂 after reconnect'
                    device.request('POST','/api/device/poll',{'sessions':[session]})
                    page.evaluate('conversationStream.resume()')
                    expect(page.locator('#messages')).to_contain_text('after reconnect')
                    expect(page.locator('#conversation-status')).to_have_text('在线')
                    page.evaluate('(id)=>selectAgent(id)',other['id'])
                    expect(page.locator('#messages')).not_to_contain_text(prefix)
                    client.request('POST','/api/jobs',{'kind':'prompt','agent':other['id'],'prompt':'second session'})
                    expect(page.locator('#messages')).to_contain_text('second session')
                    page.evaluate('(id)=>selectAgent(id)',agent['id'])
                    expect(page.locator('#messages')).to_contain_text('after reconnect')
                    expect(page.locator('#messages')).not_to_contain_text('second session')
                    expect(page.locator('#connection-label')).to_have_text('已连接')
                    expect(page.locator('#conversation-status')).to_have_text('在线')
                    # Missing more than a page must not leave an invisible history gap.
                    page.evaluate('conversationStream.pause()')
                    stamp=time.time()
                    session['messages'] += [{'id':name+'-later-'+str(i),'role':'assistant','content':'later '+str(i),'created_at':stamp+i/1000} for i in range(120)]
                    device.request('POST','/api/device/poll',{'sessions':[session]})
                    page.wait_for_timeout(1500)
                    page.evaluate('conversationStream.cursor="expired:1";conversationStream.resume()')
                    expect(page.locator('#messages [data-id]')).to_have_count(100,timeout=15000)
                    expect(page.locator('#load-older')).to_be_visible()
                    page.evaluate('(id)=>selectAgent(id)',other['id'])
                    expect(page.locator('#messages')).to_contain_text('second session')
                    page.evaluate('(id)=>selectAgent(id)',agent['id'])
                    expect(page.locator('#messages [data-id]')).to_have_count(100)
                    expect(page.locator('#load-older')).to_be_visible()
                    page.locator('#load-older').click()
                    expect(page.locator('#messages')).to_contain_text(prefix)
                    expect(page.locator('#messages [data-id]')).to_have_count(121)
                    # A stale cursor resets the snapshot and retracts cached content.
                    page.evaluate('conversationStream.pause()')
                    session['messages'][0].update(content='',internal=True)
                    device.request('POST','/api/device/poll',{'sessions':[session]})
                    page.evaluate('conversationStream.cursor="expired:1";conversationStream.resume()')
                    expect(page.locator('#messages')).not_to_contain_text(prefix,timeout=15000)
                    page.evaluate('logout(true)')
                    assert page.evaluate('conversationStream === null')
                    assert not errors,errors
                    browser.close();print(name+': SSE append, reconnect, isolation, logout, no message polling passed')
        finally:server.close()

if __name__=='__main__':main()
