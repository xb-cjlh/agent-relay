"""Connection-only events update all indicators without waiting for a message."""
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'desktop' / 'tests'))
from web_fixture import Fixture


EVENT_SOURCE = """
window.EventSource=class extends EventTarget {
  constructor(url){super();this.url=url;this.readyState=1;}
  close(){this.readyState=2;}
};
"""


def main():
    with tempfile.TemporaryDirectory() as folder:
        server = Fixture(folder).start()
        try:
            with sync_playwright() as p:
                for name in ('chromium', 'webkit'):
                    browser = getattr(p, name).launch(**({'channel': 'chrome'} if name == 'chromium' else {}))
                    page = browser.new_page()
                    page.add_init_script(EVENT_SOURCE)
                    errors = []
                    page.on('pageerror', lambda error: errors.append(str(error)))
                    page.goto(server.base, wait_until='domcontentloaded')
                    expect(page.locator('#messages')).to_contain_text('Open the')
                    page.wait_for_function('connected && stateConnected && conversationConnected')
                    expect(page.locator('#connection-label')).to_have_text('已连接')
                    expect(page.locator('#conversation-status')).to_have_text('在线')
                    expect(page.locator('#queue-hint')).to_be_empty()
                    page.locator('#prompt').fill('Keep this unsent draft')
                    page.evaluate("window.originalMessage=document.querySelector('#messages [data-id]')")
                    # Use the real stream event handlers, with no subsequent message
                    # or state changes that could incidentally repaint the header.
                    for kind in ('conversation', 'state'):
                        page.evaluate("""kind=>{
                          const stream=kind==='state'?stateStream:conversationStream;
                          stream.cursor='connection-fixture:1';stream.connect();
                          stream.source.onerror();
                        }""", kind)
                        expect(page.locator('#connection-label')).to_have_text('连接中断，正在重试')
                        expect(page.locator('#conversation-status')).to_have_text('连接中断')
                        expect(page.locator('#queue-hint')).to_contain_text('连接恢复后')
                        page.evaluate("""kind=>{
                          const stream=kind==='state'?stateStream:conversationStream;
                          stream.source.dispatchEvent(new MessageEvent('ready',{lastEventId:stream.cursor}));
                        }""", kind)
                        expect(page.locator('#connection-label')).to_have_text('已连接')
                        expect(page.locator('#conversation-status')).to_have_text('在线')
                        expect(page.locator('#queue-hint')).to_be_empty()
                        expect(page.locator('#prompt')).to_have_value('Keep this unsent draft')
                        assert page.evaluate("originalMessage===document.querySelector('#messages [data-id]')")
                    # A recovered web connection must still show an offline device.
                    page.evaluate("state.devices[0].online=false;setStreamConnected('conversation',false)")
                    page.evaluate("conversationStream.source.dispatchEvent(new MessageEvent('ready',{lastEventId:conversationStream.cursor}))")
                    expect(page.locator('#connection-label')).to_have_text('已连接')
                    expect(page.locator('#conversation-status')).to_have_text('设备离线')
                    expect(page.locator('#queue-hint')).to_contain_text('设备离线')
                    assert not errors, errors
                    print(name + ': initial sync, reconnect without new data, all indicators, retained draft/DOM and offline device passed', flush=True)
                    browser.close()
        finally:
            server.shutdown()
            server.server_close()


if __name__ == '__main__':
    main()
