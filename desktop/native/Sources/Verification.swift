import AppKit
import WebKit

extension Browser {
    func verifyServer(target:URL,to destination:URL) async {
        var result:JSON=[:]
        func waitForLogin() async throws -> WKWebView {
            for _ in 0..<100 {
                if let web=active,(try? await web.evaluateJavaScript("!!document.querySelector('#desktop-server-form:not([hidden])') && !document.querySelector('#login').hidden")) as? Bool == true {return web}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            throw RelayError(message:"Server address login control did not appear")
        }
        do {
            let web=try await waitForLogin(),initial=origin.absoluteString.trimmingCharacters(in:CharacterSet(charactersIn:"/"))
            result["login_server_field"]=try await web.evaluateJavaScript("document.getElementById('desktop-server-url').value") as? String == initial
            _ = try await web.evaluateJavaScript("document.getElementById('desktop-server-url').value='https://example.invalid/path';document.getElementById('desktop-server-form').requestSubmit()")
            for _ in 0..<50 {
                if (try? await web.evaluateJavaScript("!!document.getElementById('desktop-server-error').textContent")) as? Bool == true {break}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            let rejected=(try? await web.evaluateJavaScript("!!document.getElementById('desktop-server-error').textContent")) as? Bool == true
            result["invalid_address_preserves_server"]=origin.absoluteString.trimmingCharacters(in:CharacterSet(charactersIn:"/"))==initial && rejected
            let bytes=try JSONSerialization.data(withJSONObject:[target.absoluteString])
            let encoded=String(data:bytes,encoding:.utf8)!
            _ = try await web.evaluateJavaScript("document.getElementById('desktop-server-url').value=\(encoded)[0];document.getElementById('desktop-server-form').requestSubmit()")
            for _ in 0..<100 {
                if origin==target && active !== web {break}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            let next=try await waitForLogin()
            result["switched_window"]=origin==target && next !== web && windows.count==1
            result["new_login_address"]=try await next.evaluateJavaScript("document.getElementById('desktop-server-url').value") as? String == target.absoluteString.trimmingCharacters(in:CharacterSet(charactersIn:"/"))
            let saved=try await bridge.json("web_settings")
            result["saved_address"]=saved.string("server")==target.absoluteString.trimmingCharacters(in:CharacterSet(charactersIn:"/"))
            result["menu_entry"]=NSApp.mainMenu?.items.first?.submenu?.items.contains(where:{$0.title=="服务地址…"})==true
            if let image=try? await next.takeSnapshot(configuration:nil),let tiff=image.tiffRepresentation,let bitmap=NSBitmapImageRep(data:tiff),let bytes=bitmap.representation(using:.png,properties:[:]) {try bytes.write(to:destination.deletingPathExtension().appendingPathExtension("png"))}
            result["passed"]=result.values.allSatisfy{($0 as? Bool)==true}
        } catch {result["error"]=error.localizedDescription;result["passed"]=false}
        if let bytes=try? JSONSerialization.data(withJSONObject:result,options:[.sortedKeys,.prettyPrinted]) {try? bytes.write(to:destination)}
        NSApp.terminate(nil)
    }
    /// Read-only localhost fixture. Never automates a production conversation.
    func verify(to destination:URL) async {
        var result:JSON=[:]
        do {
            guard let web=active else{throw RelayError(message:"Window missing")}
            // Command-line launched test apps may remain backgrounded by macOS.
            // Simulate foreground visibility only inside this localhost fixture.
            for _ in 0..<80 {
                if (try? await web.evaluateJavaScript("typeof ensureStateStream === 'function'")) as? Bool == true {break}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            _ = try await web.evaluateJavaScript("Object.defineProperty(document,'hidden',{configurable:true,get:()=>false});document.dispatchEvent(new Event('visibilitychange'))")
            for _ in 0..<80 {
                if (try? await web.evaluateJavaScript("!!document.querySelector('[data-file-link]')")) as? Bool == true {break}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            _ = try await web.evaluateJavaScript("document.querySelector('[data-file-link]').click();true")
            for _ in 0..<80 {
                if (try? await web.evaluateJavaScript("document.getElementById('file-preview-info').textContent.includes('本机直读')")) as? Bool == true {break}
                try await Task.sleep(nanoseconds:100_000_000)
            }
            result["hosted_web_ui"]=try await web.evaluateJavaScript("!!document.querySelector('#sidebar') && !!document.querySelector('#prompt')")
            result["local_direct_read"]=try await web.evaluateJavaScript("document.getElementById('file-preview-info').textContent.includes('本机直读') && document.getElementById('file-preview-content').textContent.includes('Native direct fixture')")
            let png=destination.deletingLastPathComponent().appendingPathComponent("web-preview.png")
            if let image=try? await web.takeSnapshot(configuration:nil),let tiff=image.tiffRepresentation,let bitmap=NSBitmapImageRep(data:tiff),let bytes=bitmap.representation(using:.png,properties:[:]) {try bytes.write(to:png)}
            result["passed"]=result.values.allSatisfy{($0 as? Bool)==true}
        }catch{result["error"]=error.localizedDescription;result["passed"]=false}
        if let bytes=try? JSONSerialization.data(withJSONObject:result,options:[.sortedKeys,.prettyPrinted]) {try? bytes.write(to:destination)}
        NSApp.terminate(nil)
    }
}
