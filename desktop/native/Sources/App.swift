import AppKit
import WebKit

@main @MainActor enum RelayApp {
    static func main() {
        let app=NSApplication.shared, delegate=AppDelegate()
        app.delegate=delegate; app.setActivationPolicy(.regular)
        withExtendedLifetime(delegate) { app.run() }
    }
}
@MainActor final class AppDelegate:NSObject,NSApplicationDelegate,NSWindowDelegate {
    let bridge=Bridge()
    let browser=Browser()
    var status:NSStatusItem?
    func applicationDidFinishLaunching(_ notification:Notification) {
        buildMenu()
        status=NSStatusBar.system.statusItem(withLength:NSStatusItem.squareLength)
        status?.button?.image=NSImage(systemSymbolName:"point.3.connected.trianglepath.dotted",accessibilityDescription:"Relay")
        let menu=NSMenu();add(menu,"打开 Relay",#selector(show));add(menu,"服务地址…",#selector(serverSettings));menu.addItem(.separator());add(menu,"退出 Relay",#selector(quit),"q");status?.menu=menu
        Task {
            var settings:JSON=[:]
            do {try bridge.start();settings=try await bridge.json("web_settings")} catch {}
            browser.bridge=bridge
            let args=ProcessInfo.processInfo.arguments
            let override=args.firstIndex(of:"--server").flatMap{args.count>$0+1 ? args[$0+1]:nil}
            let server=override ?? settings.string("server","https://relay.chaojibot.com")
            await browser.start(server:server,cookie:override == nil ? settings.string("cookie"):"")
            if let index=args.firstIndex(of:"--verify-server"),args.count>index+1,
               let target=URL(string:args[index+1]),["127.0.0.1","localhost"].contains(target.host ?? ""),
               let output=args.firstIndex(of:"--verify-output"),args.count>output+1,
               ["127.0.0.1","localhost"].contains(browser.origin.host ?? "") {
                await browser.verifyServer(target:target,to:URL(fileURLWithPath:args[output+1]));return
            }
            if let index=args.firstIndex(of:"--verify-output"),args.count>index+1,["127.0.0.1","localhost"].contains(browser.origin.host ?? "") {
                await browser.verify(to:URL(fileURLWithPath:args[index+1]))
            }
        }
    }
    func add(_ menu:NSMenu,_ label:String,_ selector:Selector,_ key:String="") {let item=NSMenuItem(title:label,action:selector,keyEquivalent:key);item.target=self;menu.addItem(item)}
    func buildMenu(){
        let bar=NSMenu(),app=NSMenu(),file=NSMenu(title:"文件"),edit=NSMenu(title:"编辑"),view=NSMenu(title:"显示")
        add(app,"关于 Relay",#selector(about));add(app,"服务地址…",#selector(serverSettings),",");app.addItem(.separator());add(app,"退出 Relay",#selector(quit),"q")
        add(file,"在浏览器中打开",#selector(external));add(file,"关闭窗口",#selector(close),"w")
        for (label,action,key) in [("撤销",Selector(("undo:")),"z"),("剪切",#selector(NSText.cut(_:)),"x"),("复制",#selector(NSText.copy(_:)),"c"),("粘贴",#selector(NSText.paste(_:)),"v"),("全选",#selector(NSText.selectAll(_:)),"a")] {edit.addItem(NSMenuItem(title:label,action:action,keyEquivalent:key))}
        add(view,"刷新",#selector(reload),"r");add(view,"后退",#selector(back),"[");add(view,"前进",#selector(forward),"]")
        for (label,menu) in [("Relay",app),("文件",file),("编辑",edit),("显示",view)] {let item=NSMenuItem(title:label,action:nil,keyEquivalent:"");item.submenu=menu;bar.addItem(item)}
        NSApp.mainMenu=bar
    }
    @objc func show(){browser.show()}
    @objc func serverSettings(){
        guard browser.bridge != nil,!browser.switching else{return}
        let alert=NSAlert();alert.messageText="服务地址";alert.informativeText="填写你的 Relay 服务地址。保存后会关闭当前文件窗口并切换服务，下次启动继续使用。不同服务需要分别登录；设备后台进程不会随之切换。"
        let input=NSTextField(string:browser.origin.absoluteString.trimmingCharacters(in:CharacterSet(charactersIn:"/")))
        input.frame=NSRect(x:0,y:0,width:420,height:26);input.placeholderString="https://relay.example.com"
        alert.accessoryView=input;alert.addButton(withTitle:"保存并连接");alert.addButton(withTitle:"取消")
        alert.window.initialFirstResponder=input;NSApp.activate(ignoringOtherApps:true)
        guard alert.runModal() == .alertFirstButtonReturn else{return}
        let value=input.stringValue
        Task{do{try await browser.switchServer(to:value)}catch{
            let failure=NSAlert();failure.messageText="无法切换服务";failure.informativeText=error.localizedDescription;failure.runModal()
        }}
    }
    @objc func reload(){browser.active?.reload()}
    @objc func back(){browser.active?.goBack()}
    @objc func forward(){browser.active?.goForward()}
    @objc func external(){if let url=browser.active?.url {NSWorkspace.shared.open(url)}}
    @objc func close(){NSApp.keyWindow?.performClose(nil)}
    @objc func about(){NSApp.orderFrontStandardAboutPanel(nil)}
    @objc func quit(){NSApp.terminate(nil)}
    func applicationWillTerminate(_ notification:Notification){bridge.stop()}
    func applicationShouldHandleReopen(_ sender:NSApplication,hasVisibleWindows flag:Bool)->Bool {browser.show();return true}
    func applicationShouldTerminateAfterLastWindowClosed(_ sender:NSApplication)->Bool {false}
}
