import AppKit
import WebKit

@MainActor final class Browser:NSObject,WKHTTPCookieStoreObserver,NSWindowDelegate {
    var bridge:Bridge!
    var origin=URL(string:"https://relay.chaojibot.com")!
    var windows:[String:NSWindow]=[:]
    var coordinators:[String:WebCoordinator]=[:]
    var owners:[String:Set<String>]=[:]
    var lastCookie=""
    var syncTask:Task<Void,Error>?
    var switching=false
    var observingCookies=false
    var mainID=""
    var active:WKWebView? {coordinators.values.first(where:{$0.web?.window?.isKeyWindow==true})?.web ?? coordinators[mainID]?.web}
    func start(server:String,cookie:String) async {
        guard let url=URL(string:server),url.scheme=="https" || (url.scheme=="http" && ["localhost","127.0.0.1"].contains(url.host ?? "")) else {return}
        origin=url
        let store=WKWebsiteDataStore.default().httpCookieStore
        if !observingCookies {store.add(self);observingCookies=true}
        let existing=await store.allCookies()
        if !cookie.isEmpty && !existing.contains(where:{$0.name=="relay_session" && $0.domain.trimmingCharacters(in:CharacterSet(charactersIn:"."))==url.host}) {
            let properties:[HTTPCookiePropertyKey:Any]=[.name:"relay_session",.value:cookie,.domain:url.host ?? "",.path:"/",.secure:url.scheme=="https",.expires:Date(timeIntervalSinceNow:604800),HTTPCookiePropertyKey("HttpOnly"):true]
            if let value=HTTPCookie(properties:properties){await store.setCookie(value)}
        }
        bridge.event={ [weak self] name,data in
            guard let self else{return}
            for coordinator in self.coordinators.values where self.owners[data.string("id")]?.contains(coordinator.id)==true {coordinator.send("__relayEvent",["event":name,"data":data])}
        }
        let web=create(configuration:WKWebViewConfiguration())
        mainID=coordinators.values.first(where:{$0.web===web})!.id
        web.load(URLRequest(url:origin))
        show()
    }
    func trusted(_ url:URL?)->Bool {guard let url else{return false};return url.scheme==origin.scheme && url.host==origin.host && url.port==origin.port && ["/","/file","/file/"].contains(url.path)}
    func sameOrigin(_ url:URL)->Bool {url.scheme==origin.scheme && url.host==origin.host && url.port==origin.port}
    func create(configuration:WKWebViewConfiguration)->WKWebView {
        let id=UUID().uuidString,coordinator=WebCoordinator(browser:self,id:id)
        configuration.websiteDataStore = .default()
        configuration.preferences.javaScriptCanOpenWindowsAutomatically=false
        let controller=WKUserContentController()
        if let file=Bundle.main.url(forResource:"accelerator",withExtension:"js"),let source=try? String(contentsOf:file,encoding:.utf8) {controller.addUserScript(WKUserScript(source:source,injectionTime:.atDocumentStart,forMainFrameOnly:true))}
        controller.add(coordinator,name:"relay");configuration.userContentController=controller
        let web=WKWebView(frame:.zero,configuration:configuration)
        web.navigationDelegate=coordinator;web.uiDelegate=coordinator;web.allowsBackForwardNavigationGestures=true
        coordinator.web=web;coordinators[id]=coordinator
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:1180,height:800),styleMask:[.titled,.closable,.miniaturizable,.resizable],backing:.buffered,defer:false)
        window.title="Relay";window.identifier=NSUserInterfaceItemIdentifier(id);window.delegate=self;window.isReleasedWhenClosed=false
        window.contentView=web;window.minSize=NSSize(width:760,height:520);window.center();window.makeKeyAndOrderFront(nil)
        windows[id]=window
        return web
    }
    func show(){windows[mainID]?.makeKeyAndOrderFront(nil);NSApp.activate(ignoringOtherApps:true)}
    func switchServer(to value:String) async throws {
        guard !switching else{return};switching=true;defer{switching=false}
        if let task=syncTask {_ = try? await task.value}
        let result=try await bridge.json("web_server",["server":value])
        let old=Array(windows.values)
        for coordinator in coordinators.values {
            coordinator.navigationGeneration += 1;coordinator.web?.stopLoading()
            coordinator.web?.configuration.userContentController.removeScriptMessageHandler(forName:"relay")
            coordinator.web?.navigationDelegate=nil
        }
        owners.removeAll();windows.removeAll();coordinators.removeAll();mainID="";lastCookie=""
        for window in old {window.delegate=nil;window.close()}
        await start(server:result.string("server"),cookie:"")
        switching=false
        try? await sync()
    }
    func sync() async throws {
        guard !switching else{return}
        if let task=syncTask {try await task.value;return}
        let task=Task { @MainActor in
            while true {
                let cookies=await WKWebsiteDataStore.default().httpCookieStore.allCookies()
                let cookie=cookies.first{$0.name=="relay_session" && $0.domain.trimmingCharacters(in:CharacterSet(charactersIn:"."))==self.origin.host}?.value ?? ""
                if cookie==self.lastCookie{return}
                _ = try await self.bridge.call("web_session",["server":self.origin.absoluteString,"cookie":cookie])
                self.lastCookie=cookie
                if cookie.isEmpty {self.owners.removeAll();for (id,window) in self.windows where id != self.mainID {window.close()}}
                // Cookies may have changed while identity and device state were loading.
            }
        }
        syncTask=task
        defer{syncTask=nil}
        try await task.value
    }
    func cookiesDidChange(in cookieStore:WKHTTPCookieStore){Task {try? await sync()}}
    func release(_ handle:String,owner:String) async {
        owners[handle]?.remove(owner)
        if owners[handle]?.isEmpty != false {owners.removeValue(forKey:handle);_ = try? await bridge.call("close_file",["id":handle])}
    }
    func windowShouldClose(_ sender:NSWindow)->Bool {
        if sender.identifier?.rawValue==mainID {sender.orderOut(nil);return false};return true
    }
    func windowWillClose(_ notification:Notification){
        guard let window=notification.object as? NSWindow,let id=window.identifier?.rawValue else{return}
        for (handle,users) in owners where users.contains(id) {Task{await release(handle,owner:id)}}
        coordinators.removeValue(forKey:id);windows.removeValue(forKey:id)
    }
}
@MainActor final class WebCoordinator:NSObject,WKScriptMessageHandler,WKNavigationDelegate,WKUIDelegate,WKDownloadDelegate {
    weak var browser:Browser?
    weak var web:WKWebView?
    let id:String
    var navigationGeneration=0
    init(browser:Browser,id:String){self.browser=browser;self.id=id}
    func send(_ name:String,_ value:JSON){
        guard browser?.trusted(web?.url)==true,let bytes=try? JSONSerialization.data(withJSONObject:value) else{return}
        let script="window.\(name)?.(JSON.parse(new TextDecoder().decode(Uint8Array.from(atob('\(bytes.base64EncodedString())'),c=>c.charCodeAt(0)))))"
        web?.evaluateJavaScript(script,completionHandler:nil)
    }
    func userContentController(_ controller:WKUserContentController,didReceive message:WKScriptMessage){
        guard let browser,!browser.switching,browser.coordinators[id]===self,message.frameInfo.isMainFrame,browser.trusted(message.frameInfo.request.url),let request=message.body as? JSON,let sequence=request["id"] as? Int else{return}
        let method=request.string("method"),args=request.object("args"),handle=args.string("id")
        if method=="set_server" {
            Task{do{try await browser.switchServer(to:args.string("server"))}catch{send("__relayReply",["id":sequence,"error":error.localizedDescription])}}
            return
        }
        guard ["fast_file","native_file","close_file","native_share"].contains(method),handle.range(of:"^file_native[a-f0-9]{32}$",options:.regularExpression) != nil else{return}
        let generation=navigationGeneration
        Task{
            do {
                try await browser.sync()
                guard generation==navigationGeneration,!browser.switching,browser.coordinators[id]===self else{return}
                if method=="close_file" {await browser.release(handle,owner:id);send("__relayReply",["id":sequence,"result":[:]]);return}
                let result=try await browser.bridge.call(method,args)
                guard generation==navigationGeneration,!browser.switching,browser.coordinators[id]===self else {
                    if method=="fast_file" {await browser.release(handle,owner:id)}
                    return
                }
                if !(result is NSNull){browser.owners[handle,default:[]].insert(id)}
                send("__relayReply",["id":sequence,"result":result])
            }catch{send("__relayReply",["id":sequence,"error":error.localizedDescription])}
        }
    }
    func webView(_ webView:WKWebView,decidePolicyFor action:WKNavigationAction,decisionHandler:@escaping(WKNavigationActionPolicy)->Void){
        guard let browser,let url=action.request.url else{decisionHandler(.cancel);return}
        if action.shouldPerformDownload {decisionHandler(.download);return}
        if browser.sameOrigin(url)||["about","blob"].contains(url.scheme ?? "") {decisionHandler(.allow)}
        else {if action.navigationType == .linkActivated && ["https","http","mailto"].contains(url.scheme ?? ""){NSWorkspace.shared.open(url)};decisionHandler(.cancel)}
    }
    func webView(_ webView:WKWebView,decidePolicyFor response:WKNavigationResponse,decisionHandler:@escaping(WKNavigationResponsePolicy)->Void){decisionHandler(response.canShowMIMEType ? .allow:.download)}
    func webView(_ webView:WKWebView,navigationAction:WKNavigationAction,didBecome download:WKDownload){download.delegate=self}
    func webView(_ webView:WKWebView,navigationResponse:WKNavigationResponse,didBecome download:WKDownload){download.delegate=self}
    func download(_ download:WKDownload,decideDestinationUsing response:URLResponse,suggestedFilename:String,completionHandler:@escaping(URL?)->Void){let panel=NSSavePanel();panel.nameFieldStringValue=suggestedFilename;panel.begin{completionHandler($0 == .OK ? panel.url:nil)}}
    func webView(_ webView:WKWebView,createWebViewWith configuration:WKWebViewConfiguration,for navigationAction:WKNavigationAction,windowFeatures:WKWindowFeatures)->WKWebView?{
        guard let browser,let url=navigationAction.request.url,browser.sameOrigin(url) else{if let url=navigationAction.request.url,["https","http"].contains(url.scheme ?? ""){NSWorkspace.shared.open(url)};return nil}
        return browser.create(configuration:configuration)
    }
    func webView(_ webView:WKWebView,runOpenPanelWith parameters:WKOpenPanelParameters,initiatedByFrame frame:WKFrameInfo,completionHandler:@escaping([URL]?)->Void){let panel=NSOpenPanel();panel.allowsMultipleSelection=parameters.allowsMultipleSelection;panel.canChooseDirectories=false;panel.begin{completionHandler($0 == .OK ? panel.urls:nil)}}
    func webView(_ webView:WKWebView,didStartProvisionalNavigation navigation:WKNavigation!){
        navigationGeneration += 1
        guard let browser else{return}
        for (handle,users) in browser.owners where users.contains(id) {Task{await browser.release(handle,owner:id)}}
    }
    func webView(_ webView:WKWebView,didFinish navigation:WKNavigation!){Task{try? await browser?.sync()}}
}
