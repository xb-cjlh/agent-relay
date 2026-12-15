"""Real SSE -> DOM activity updates; no model or external server requests."""
from pathlib import Path
import sys,tempfile,time
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from scripts.devtools import Server,Client
from test_relay import TOKEN
from test_tool_activity import tool
from playwright.sync_api import sync_playwright,expect


def main():
 with tempfile.TemporaryDirectory() as directory:
  server=Server(('127.0.0.1',0),Path(directory)/'data',TOKEN)
  base='http://127.0.0.1:'+str(server.server_port);client=Client(base,TOKEN)
  try:
   identity=client.request('POST','/api/register',{'name':'Work Mac','platform':'test','roots':[], 'capabilities':{'codex':True,'claude':True,'unlimited_tasks':True,'tool_activity':True}})
   device=Client(base,identity['token'])
   with sync_playwright() as p:
    for name,engine,mobile in [('Chromium',p.chromium,False),('WebKit',p.webkit,True)]:
     chrome=Path('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
     browser=engine.launch(**({'executable_path':str(chrome)} if not mobile and chrome.exists() else {}))
     context=browser.new_context(**(p.devices['iPhone 13'] if mobile else {'viewport':{'width':1440,'height':1000}}))
     page=context.new_page();errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
     page.goto(base);server.browser_login(page)
     agent=client.request('POST','/api/agents',{'device':identity['id'],'kind':'claude' if mobile else 'codex','name':name,'cwd':'/tmp/demo'})
     job=client.request('POST','/api/jobs',{'kind':'prompt','agent':agent['id'],'prompt':'Check the build'})
     device.request('POST','/api/device/poll',{'capacity':1})
     page.evaluate('refresh()');page.wait_for_function('id=>state.agents.some(a=>a.id===id)',arg=agent['id'])
     page.evaluate('id=>selectAgent(id)',agent['id'])
     entries=[tool('call-'+str(i),status='succeeded',output='ok',at=time.time()-20+i) for i in range(15)]
     entries.append(tool('current',output='checking files\n'))
     def report():device.request('POST','/api/device/poll',{'capabilities':{'codex':True,'claude':True,'unlimited_tasks':True,'tool_activity':True},'active':[{'id':job['id'],'output':'I am checking the build.','tool_activity':entries}]})
     report()
     panel=page.locator('#tool-activity');log=page.locator('#tool-activity-log')
     expect(panel).to_be_visible();expect(panel).to_have_attribute('open','')
     expect(log.locator('.tool-entry')).to_have_count(16)
     expect(page.locator('#tool-activity-status')).to_contain_text('执行中')
     last=log.locator('.tool-entry').last
     expect(last.locator('.tool-entry-output')).to_have_text('checking files\n')
     last.evaluate('(el)=>el.dataset.preserved="yes"')
     # Watching new output follows the terminal, without replacing its rows.
     entries[-1]['output']+='step completed\n';entries[-1]['updated_at']=time.time();report()
     expect(last.locator('.tool-entry-output')).to_contain_text('step completed')
     expect(last).to_have_attribute('data-preserved','yes')
     assert log.evaluate('(e)=>e.scrollHeight-e.scrollTop-e.clientHeight')<30
     log.evaluate('(e)=>{e.scrollTop=0;e.dispatchEvent(new Event("scroll"))}')
     before=log.evaluate('(e)=>e.scrollTop')
     entries[-1]['output']+='more output\n';entries[-1]['updated_at']=time.time();report()
     expect(last.locator('.tool-entry-output')).to_contain_text('more output')
     assert log.evaluate('(e)=>e.scrollTop')==before
     expect(page.locator('#tool-activity-follow')).to_be_visible();page.locator('#tool-activity-follow').click()
     assert log.evaluate('(e)=>e.scrollHeight-e.scrollTop-e.clientHeight')<30
     # HTML-like command output stays text, even when expanded.
     entries[-1]['output']+='<img src=x onerror=alert(1)>\n';entries[-1]['updated_at']=time.time();report()
     expect(last.locator('.tool-entry-output')).to_contain_text('<img src=x')
     expect(log.locator('img')).to_have_count(0)
     # A manually collapsed panel stays collapsed across updates.
     panel.locator('summary').first.click();expect(panel).not_to_have_attribute('open','')
     entries[-1]['output']+='tests passed\n';entries[-1]['updated_at']=time.time();report()
     expect(last.locator('.tool-entry-output')).to_contain_text('tests passed')
     expect(panel).not_to_have_attribute('open','')
     panel.locator('summary').first.click()
     screenshot=Path('test-results')/('tool-activity-'+name.lower()+'.png');screenshot.parent.mkdir(exist_ok=True)
     page.screenshot(path=str(screenshot))
     entries[-1].update(status='succeeded',updated_at=time.time())
     device.request('POST','/api/device/jobs/'+job['id']+'/complete',{'status':'succeeded','output':'Build passed.','tool_activity':entries})
     expect(page.locator('#tool-activity-status')).to_have_text('已结束')
     page.reload();expect(page.locator('#tool-activity')).to_be_visible()
     panel=page.locator('#tool-activity');panel.locator('summary').first.click()
     expect(page.locator('#tool-activity-log .tool-entry')).to_have_count(16)
     assert not errors,errors
     page.evaluate('logout(true)');expect(page.locator('#tool-activity-log')).to_be_empty()
     print(name+': live updates, stable rows, scroll control, collapse, refresh, HTML escaping and logout passed',flush=True)
     context.close();browser.close()
  finally:server.close()


if __name__=='__main__':main()
