"""Real browser cache restoration, incremental switches, durable storage and corruption recovery."""
import sys,tempfile,time,json
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Client,Server
from test_relay import TOKEN
from playwright.sync_api import expect,sync_playwright


def main():
    with tempfile.TemporaryDirectory() as temporary:
        server=Server(('127.0.0.1',0),Path(temporary)/'data',TOKEN)
        base='http://127.0.0.1:'+str(server.server_port);client=Client(base,TOKEN)
        identity=client.request('POST','/api/register',{'name':'cache','platform':'fixture','roots':[],'capabilities':{'codex':True,'unlimited_tasks':True}})
        device=Client(base,identity['token'])
        try:
            with sync_playwright() as p:
                for name,engine in [('Chromium',p.chromium),('WebKit',p.webkit)]:
                    now=time.time()-300;prefix='large cached reply '+('文字🙂 '*6000)
                    sessions=[{'kind':'codex','session_id':name+suffix,'name':name+suffix,'cwd':'/cache/'+name,'updated_at':now+200,'busy':False,
                               'messages':[{'id':name+suffix+str(i),'role':'assistant','content':prefix if i==109 else 'line '+str(i),'created_at':now+i} for i in range(110)]} for suffix in ['A','B']]
                    device.request('POST','/api/device/poll',{'sessions':sessions})
                    agents=client.request('GET','/api/state')['agents'];a=next(x for x in agents if x['session_id']==name+'A');b=next(x for x in agents if x['session_id']==name+'B')
                    chrome=Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
                    browser=engine.launch(**({'executable_path':str(chrome)} if name=='Chromium' and chrome.exists() else {}))
                    page=browser.new_page(viewport={'width':1100,'height':750});errors=[];replies=[];requests=[]
                    page.on('pageerror',lambda e:errors.append(str(e)))
                    page.on('request',lambda r:requests.append(r.url))
                    def capture(response):
                        if '/messages/sync' in response.url and response.status==200:replies.append(response.json())
                    page.on('response',capture)
                    page.goto(base);server.browser_login(page)
                    page.wait_for_function('()=>stateStream?.cursor')
                    page.evaluate('(id)=>selectAgent(id)',a['id'])
                    expect(page.locator('#messages')).to_contain_text(prefix)
                    page.locator('#load-older').click();expect(page.locator('#messages [data-id]')).to_have_count(110)
                    page.evaluate('()=>{$("message-scroll").scrollTop=300;saveConversationView();}')
                    page.evaluate('(id)=>selectAgent(id)',b['id']);expect(page.locator('#messages')).to_contain_text(prefix)
                    page.wait_for_function('()=>conversationStream?.cursor && stateStream?.source')
                    page.wait_for_timeout(1200);requests.clear();replies.clear()
                    page.evaluate('(id)=>selectAgent(id)',a['id'])
                    expect(page.locator('#messages [data-id]')).to_have_count(110)
                    page.wait_for_function('()=>conversationStream?.source?.readyState===1')
                    page.wait_for_timeout(1200)
                    assert not replies,'Switching back should replay instead of downloading a snapshot'
                    assert not any('/api/state/' in u for u in requests),requests
                    assert page.evaluate('()=>Math.abs($("message-scroll").scrollTop-300)<5')
                    # While inactive, an old message can be corrected or hidden remotely.
                    page.evaluate('(id)=>selectAgent(id)',b['id'])
                    sessions[0]['messages'][0]['content']='corrected cached history'
                    sessions[0]['messages'][1].update(content='',internal=True)
                    device.request('POST','/api/device/poll',{'sessions':[sessions[0]]})
                    page.evaluate('(id)=>selectAgent(id)',a['id'])
                    expect(page.locator('#messages')).to_contain_text('corrected cached history')
                    expect(page.locator('#messages [data-id]')).to_have_count(109)
                    # A stale cursor falls back to hashes, with no retransmitted bodies.
                    page.evaluate('()=>{conversationStream.pause();conversationStream.cursor="expired:1";conversationStream.resume();}')
                    page.wait_for_function('()=>conversationStream.cursor && !conversationStream.cursor.startsWith("expired")')
                    assert replies and replies[-1]['messages']==[],replies
                    replies.clear()
                    # IndexedDB survives a full page reload; the cache remains authoritative only after sync.
                    page.evaluate('async()=>{saveConversationView();await RelayViewCache.flush();}')
                    page.reload();page.wait_for_function('()=>conversationStream?.source?.readyState===1 && stateStream?.cursor')
                    expect(page.locator('#messages [data-id]')).to_have_count(109)
                    assert all(not r['messages'] for r in replies),replies
                    # Corrupted durable data is rejected, rather than trusted with a good cursor.
                    page.evaluate('async(id)=>{await RelayViewCache.transaction("readwrite",store=>{const key=RelayViewCache.key(currentUser.id,"conversation",id);store.get(key).onsuccess=e=>{const row=e.target.result;row.value.messages[0].content="CORRUPTED CACHE";store.put(row);};});}',a['id'])
                    replies.clear();page.reload();page.wait_for_function('()=>conversationStream?.source?.readyState===1')
                    expect(page.locator('#messages')).not_to_contain_text('CORRUPTED CACHE')
                    assert any(r['messages'] for r in replies)
                    page.evaluate('()=>logout(true)');expect(page.locator('#login')).to_be_visible()
                    assert page.evaluate('async(id)=>!(await RelayViewCache.get("fixture","conversation",id))',a['id'])
                    assert page.evaluate('async()=>{await RelayViewCache.flush();return await RelayViewCache.transaction("readonly",(store,result)=>{store.getAll().onsuccess=e=>result(e.target.result.every(row=>row.owner!=="fixture"));});}')
                    # A delayed write from before logout cannot repopulate a reactivated account.
                    assert page.evaluate('''async()=>{
                      const cache=RelayViewCache,owner='logout-race';cache.activate(owner);
                      const original=cache.checksum;let release;
                      cache.checksum=async()=>{await new Promise(resolve=>{release=resolve;});return 'delayed';};
                      cache.put(owner,'conversation','race',{messages:[]});const writing=cache.flush();
                      await cache.clear(owner);cache.activate(owner);release();await writing;cache.checksum=original;
                      return await cache.transaction('readonly',(store,result)=>{store.getAll().onsuccess=e=>result(!e.target.result.some(row=>row.owner===owner));});
                    }''')
                    assert not errors,errors
                    browser.close();print(name+': cached switches, scrolling, stale cursors, reload, corrupt cache and logout passed',flush=True)
        finally:server.close()

if __name__=='__main__':main()
