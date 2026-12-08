"""Public desktop download routing and byte-range support on the real Java API."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import urllib.error
import urllib.request
from scripts.devtools import Server


class DesktopDownloadsCase(unittest.TestCase):
    def test_public_download_and_range(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory); downloads=root/'downloads'
            folder=downloads/'desktop/0.3.0';folder.mkdir(parents=True)
            payload=b'relay-desktop-download-fixture'
            name='Relay-0.3.0-universal.dmg';url='/downloads/desktop/0.3.0/'+name
            (folder/name).write_bytes(payload)
            (folder/'SHA256SUMS').write_text(hashlib.sha256(payload).hexdigest()+'  '+name+'\n')
            (downloads/'desktop/current.json').write_text(json.dumps({'version':'0.3.0','url':url}))
            server=Server(('127.0.0.1',0),root/'data',None,environment={'RELAY_DOWNLOADS':str(downloads)})
            base='http://127.0.0.1:'+str(server.server_port)
            try:
                with urllib.request.urlopen(base+'/downloads/mac') as response:
                    self.assertEqual(response.url,base+url)
                    self.assertEqual(response.read(),payload)
                    self.assertIn(name,response.headers['Content-Disposition'])
                    self.assertIn('immutable',response.headers['Cache-Control'])
                with urllib.request.urlopen(urllib.request.Request(base+url,method='HEAD')) as response:
                    self.assertEqual(int(response.headers['Content-Length']),len(payload))
                    self.assertEqual(response.read(),b'')
                with urllib.request.urlopen(urllib.request.Request(base+url,headers={'Range':'bytes=0-4'})) as response:
                    self.assertEqual(response.status,206)
                    self.assertEqual(response.read(),payload[:5])
                (downloads/'desktop/current.json').unlink()
                with self.assertRaises(urllib.error.HTTPError) as error:urllib.request.urlopen(base+'/downloads/mac')
                self.assertEqual(error.exception.code,404)
            finally:server.close()
