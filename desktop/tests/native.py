"""Exercise the shipped app against a local copy of the hosted web interface."""
import json
import pathlib
import subprocess
import sys
import tempfile
from web_fixture import Fixture

app = pathlib.Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as directory:
    server = Fixture(directory).start()
    output = pathlib.Path(directory)/'result.json'
    try:
        subprocess.run([str(app/'Contents/MacOS/Relay'), '--server',server.base,'--verify-output',str(output)],
                       check=True, timeout=50, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        result = json.loads(output.read_text())
        result['no_cloud_file_jobs'] = not any(method=='POST' and not path.split('?')[0].endswith('/sync') for method,path in server.requests)
        print(json.dumps(result))
        if not result.get('passed'): print(server.requests)
        assert all(result.values()), result
        destination=pathlib.Path(__file__).resolve().parents[1]/'screenshots'/'web-preview.png'
        destination.parent.mkdir(exist_ok=True)
        destination.write_bytes((output.parent/'web-preview.png').read_bytes())
    finally:
        server.shutdown();server.server_close()
