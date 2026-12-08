"""Real WebKit login form switches origins, saves the choice and reopens it."""
import http.server
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import threading
from web_fixture import Handler


class Login(Handler):
    def do_GET(self):
        if self.path == '/api/auth/session':
            self.server.cookies.append(self.headers.get('Cookie', ''))
            return self.reply({'authenticated': False})
        return super().do_GET()


app = pathlib.Path(sys.argv[1]).resolve()
servers = []
with tempfile.TemporaryDirectory() as directory:
    root = pathlib.Path(directory)
    env = dict(os.environ, HOME=directory, AM_CONFIG_DIR=str(root/'config'))
    for _ in range(2):
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Login)
        server.requests = [];server.cookies = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        servers.append(server)
    first = 'http://127.0.0.1:' + str(servers[0].server_port)
    second = 'http://localhost:' + str(servers[1].server_port)
    (root/'config').mkdir()
    (root/'config/config.json').write_text(json.dumps({'server': first, 'token': 'test-only-unused'}))
    try:
        for count, target in enumerate((second, first)):
            result = root/f'result-{count}.json'
            subprocess.run([str(app/'Contents/MacOS/Relay'), '--verify-server', target,
                            '--verify-output', str(result)], env=env, check=True, timeout=50)
            value = json.loads(result.read_text())
            assert value['passed'], value
            prefs = json.loads((root/'Library/Application Support/Relay/preferences.json').read_text())
            assert prefs['server'] == target
            if count == 0:
                saved = pathlib.Path('.local/server-settings-login.png')
                saved.parent.mkdir(exist_ok=True)
                saved.write_bytes(result.with_suffix('.png').read_bytes())
            print(json.dumps(value), flush=True)
    finally:
        for server in servers:
            server.shutdown();server.server_close()
