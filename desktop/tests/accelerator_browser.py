"""Hosted UI + native bridge contract, without a real account or device mutation."""
import json
import pathlib
import tempfile
from playwright.sync_api import expect, sync_playwright
from web_fixture import Fixture, ROOT

with tempfile.TemporaryDirectory() as directory:
    server=Fixture(directory).start()
    try:
        with sync_playwright() as p:
            browser=p.chromium.launch(**({'channel':'chrome'} if pathlib.Path('/Applications/Google Chrome.app').exists() else {}))
            context=browser.new_context(accept_downloads=True,viewport={'width':1280,'height':850})
            context.add_init_script("""
                window.nativeCalls=[];window.nativeRoute='local';window.nativeText='# Native direct fixture';
                window.webkit={messageHandlers:{relay:{postMessage:async message=>{
                  nativeCalls.push(message);const {id,method,args}=message;
                  if(method==='fast_file'&&nativeRoute==='error'){queueMicrotask(()=>__relayReply({id,error:'本机读取失败：文件暂不可用'}));return;}
                  const bytes=new TextEncoder().encode(nativeText);
                  const digest=[...new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))].map(n=>n.toString(16).padStart(2,'0')).join('');
                  const file={id:args.id,name:'note.md',size:bytes.length,route:nativeRoute,sha256:digest,base64:btoa(nativeText)};
                  queueMicrotask(()=>__relayReply({id,result:method==='fast_file'&&nativeRoute==='fallback'?null:method==='fast_file'||method==='native_file'?file:{}}));
                }}}};
            """)
            context.add_init_script(path=str(ROOT/'desktop/web/accelerator.js'))
            page=context.new_page(); errors=[]; page.on('pageerror',lambda error:errors.append(str(error)))
            page.goto(server.base);page.locator('[data-file-link]').first.click()
            expect(page.locator('#file-preview-info')).to_contain_text('本机直读')
            expect(page.locator('#file-preview-content')).to_contain_text('Native direct fixture')
            assert not any(m=='POST' and not path.split('?')[0].endswith('/sync') for m,path in server.requests)
            # Backgrounding retains the watcher and data; update events refresh the real web preview.
            page.evaluate("Object.defineProperty(document,'hidden',{get:()=>true,configurable:true});document.dispatchEvent(new Event('visibilitychange'))")
            assert not page.evaluate("nativeCalls.some(c=>c.method==='close_file')")
            page.evaluate("Object.defineProperty(document,'hidden',{get:()=>false,configurable:true});document.dispatchEvent(new Event('visibilitychange'));nativeText='# Changed document';__relayEvent({event:'fast_file',data:{id:filePreview.nativeId}})")
            expect(page.locator('#file-preview-content')).to_contain_text('Changed document')
            with page.expect_download() as result:page.locator('#download-file-preview').click()
            assert pathlib.Path(result.value.path()).read_text()=='# Changed document'
            # Independent file page renders and downloads the same native handle, without server files.
            native_id=page.evaluate('filePreview.nativeId')
            popup=context.new_page();popup.goto(server.base+'/file#'+native_id)
            expect(popup.locator('#shared-file-content')).to_contain_text('Native direct fixture')
            with popup.expect_download() as result:popup.locator('#shared-file-download').click()
            assert pathlib.Path(result.value.path()).read_text()=='# Native direct fixture'
            page.locator('#close-file-preview').click()
            assert page.evaluate("nativeCalls.some(c=>c.method==='close_file')")
            page.evaluate("nativeRoute='error'");page.locator('[data-file-link]').first.click()
            expect(page.locator('#file-preview-info')).to_contain_text('本机读取失败')
            assert not any(m=='POST' and not path.split('?')[0].endswith('/sync') for m,path in server.requests)
            page.evaluate("nativeRoute='local'");page.locator('#retry-file-preview').click()
            expect(page.locator('#file-preview-info')).to_contain_text('本机直读')
            assert not any(m=='POST' and not path.split('?')[0].endswith('/sync') for m,path in server.requests)
            page.locator('#close-file-preview').click()
            # LAN transfer displays its source and falls back if the peer drops.
            page.evaluate("nativeRoute='lan'");page.locator('[data-file-link]').first.click()
            expect(page.locator('#file-preview-info')).to_contain_text('局域网直传')
            page.evaluate("__relayEvent({event:'fast_file_error',data:{id:filePreview.nativeId,error:'peer gone'}})")
            expect(page.locator('#file-preview-content')).to_contain_text('Changed document')
            page.wait_for_function('filePreview.nativeId === undefined')
            page.wait_for_timeout(100)
            assert ('POST','/api/jobs') in server.requests
            assert not errors,errors
            print(json.dumps({'hosted_ui':True,'local_no_upload':True,'watch_background_and_updates':True,'native_download':True,'standalone_preview_download':True,'lan_fallback_retains_content':True}))
            browser.close()
    finally:server.shutdown();server.server_close()
