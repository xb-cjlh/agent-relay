"""Native local/LAN events reuse preview DOM in panes and standalone windows."""
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'desktop' / 'tests'))
from web_fixture import Fixture, ROOT


BRIDGE = """
window.nativeName='note.md';window.nativeText='# Keep heading\\n\\nTail 0';
window.webkit={messageHandlers:{relay:{postMessage:async({id,method,args})=>{
  const bytes=new TextEncoder().encode(nativeText);
  const digest=[...new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))].map(n=>n.toString(16).padStart(2,'0')).join('');
  const file={id:args.id,name:nativeName,size:bytes.length,route:'local',sha256:digest,base64:btoa(String.fromCharCode(...bytes))};
  queueMicrotask(()=>__relayReply({id,result:method==='fast_file'||method==='native_file'?file:{}}));
}}}};
"""


def main():
    with tempfile.TemporaryDirectory() as directory:
        server = Fixture(directory).start()
        try:
            with sync_playwright() as p:
                for name, mobile in (('chromium', False), ('webkit', False), ('webkit', True)):
                    browser = getattr(p, name).launch(**({'channel': 'chrome'} if name == 'chromium' else {}))
                    context = browser.new_context(viewport={'width': 390, 'height': 844} if mobile else {'width': 1280, 'height': 850}, is_mobile=mobile, has_touch=mobile)
                    context.add_init_script(BRIDGE)
                    context.add_init_script(path=str(ROOT / 'desktop/web/accelerator.js'))
                    page = context.new_page()
                    errors = []
                    context.on('page', lambda tab: tab.on('pageerror', lambda error: errors.append(str(error))))
                    page.on('pageerror', lambda error: errors.append(str(error)))
                    page.goto(server.base)
                    page.locator('[data-file-link]').first.click()
                    expect(page.locator('#file-preview-content')).to_contain_text('Tail 0')
                    handle = page.evaluate('filePreview.nativeId')
                    popup = context.new_page()
                    popup.goto(server.base + '/file#' + handle)
                    popup.bring_to_front()
                    expect(popup.locator('#shared-file-content')).to_contain_text('Tail 0')
                    # A real native event invokes the existing preview/load paths.
                    for tab, selector in ((page, '#file-preview-content'), (popup, '#shared-file-content')):
                        tab.evaluate("s=>{window.kept=document.querySelector(s+' h1');getSelection().selectAllChildren(kept)}", selector)
                        tab.evaluate("id=>{nativeText='# Keep heading\\n\\nTail 1';__relayEvent({event:'fast_file',data:{id}})}", handle)
                        expect(tab.locator(selector)).to_contain_text('Tail 1')
                        assert tab.evaluate("s=>kept===document.querySelector(s+' h1')", selector)
                        assert tab.evaluate('getSelection().toString()') == 'Keep heading'
                    # Standalone HTML must also retain its iframe, runtime and input.
                    popup.evaluate("nativeName='report.html'")
                    html = '<!doctype html><html><body><h1 id="title">Version 0</h1><input id="draft"><details id="details"><summary>Details</summary>Open</details><div id="scroller" style="height:100px;overflow:auto"><div style="height:1000px">Nested scroll</div></div><script>window.boots=(window.boots||0)+1;const version=0;</script>' + '<p>Long content</p>'*120 + '</body></html>'
                    popup.evaluate("([id,html])=>{nativeText=html;__relayEvent({event:'fast_file',data:{id}})}", [handle, html])
                    frame = popup.frame_locator('.html-file-frame')
                    expect(frame.locator('h1')).to_have_text('Version 0')
                    frame.locator('input').fill('keep my draft')
                    popup.evaluate("window.keptFrame=document.querySelector('.html-file-frame')")
                    popup.evaluate("([id,html])=>{nativeText=html;__relayEvent({event:'fast_file',data:{id}})}", [handle, html.replace('Version 0', 'Version 1')])
                    expect(frame.locator('h1')).to_have_text('Version 1')
                    assert popup.evaluate("keptFrame===document.querySelector('.html-file-frame')")
                    expect(frame.locator('input')).to_have_value('keep my draft')
                    assert frame.locator('body').evaluate('()=>window.boots') == 1
                    frame.locator('#details summary').click()
                    expect(frame.locator('#details')).to_have_attribute('open', '')
                    frame.locator('body').evaluate("()=>{window.scrollTo(0,420);document.querySelector('#scroller').scrollTop=130;}")
                    # Changed scripts must prepare offscreen, with no visible blank or scroll reset.
                    popup.evaluate("""()=>{window.samples=[];window.sampling=true;const sample=()=>{if(!sampling)return;samples.push(!!document.querySelector('iframe.html-file-frame'));requestAnimationFrame(sample)};sample();window.addEventListener('message',e=>{if(e.data?.type==='scroll-probe'&&e.source===document.querySelector('iframe.html-file-frame')?.contentWindow)samples.push(e.data.y===420);})}""")
                    for version in range(2, 5):
                        updated = html.replace('Version 0', 'Version '+str(version)).replace('const version=0;', 'const version='+str(version)+';function probe(){parent.postMessage({type:"scroll-probe",y:scrollY},"*");requestAnimationFrame(probe)}requestAnimationFrame(probe);')
                        popup.evaluate("([id,html])=>{nativeText=html;__relayEvent({event:'fast_file',data:{id}})}", [handle, updated])
                        expect(frame.locator('h1')).to_have_text('Version '+str(version))
                        expect(frame.locator('input')).to_have_value('keep my draft')
                        expect(frame.locator('#details')).to_have_attribute('open', '')
                        assert frame.locator('body').evaluate('()=>scrollY') == 420
                        assert frame.locator('#scroller').evaluate('(e)=>e.scrollTop') == 130
                        assert frame.locator('body').evaluate('()=>window.boots') == 1
                    popup.evaluate('sampling=false')
                    assert popup.evaluate('samples.length>0 && samples.every(Boolean)'), popup.evaluate('samples')
                    expect(popup.locator('.html-file-pending')).to_have_count(0)
                    frame.locator('input').focus()
                    frame.locator('input').evaluate("e=>{e.setSelectionRange(2,6);scrollTo(0,420)}")
                    # A newer write arriving during preparation supersedes the pending frame.
                    rapid = [html.replace('Version 0', 'Version '+str(v)).replace('const version=0;', 'const version='+str(v)+';') for v in (5, 6)]
                    popup.evaluate("([id,a,b])=>{nativeText=a;__relayEvent({event:'fast_file',data:{id}});setTimeout(()=>{nativeText=b;__relayEvent({event:'fast_file',data:{id}})},10)}", [handle, *rapid])
                    expect(frame.locator('h1')).to_have_text('Version 6')
                    # WebKit requires another user gesture to focus an input in a
                    # fresh sandbox. Its value, selection and scroll still survive.
                    if name == 'chromium':
                        expect(frame.locator('#draft')).to_be_focused()
                    assert frame.locator('input').evaluate('e=>[e.selectionStart,e.selectionEnd]') == [2, 6]
                    assert frame.locator('body').evaluate('()=>scrollY') == 420
                    expect(popup.locator('.html-file-pending')).to_have_count(0)
                    assert not errors, errors
                    print(name + (' mobile' if mobile else '') + ': pane/standalone updates preserve DOM; changed scripts keep the preview visible and restore page/nested scroll, drafts and details', flush=True)
                    context.close()
                    browser.close()
        finally:
            server.shutdown()
            server.server_close()


if __name__ == '__main__':
    main()
