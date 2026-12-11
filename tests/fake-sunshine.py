import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

NAME, UUID = sys.argv[1], sys.argv[2]

SERVERINFO = f"""<?xml version="1.0" encoding="utf-8"?>
<root status_code="200">
<hostname>{NAME}</hostname>
<appversion>7.1.431.-1</appversion>
<GfeVersion>3.23.0.74</GfeVersion>
<uniqueid>{UUID}</uniqueid>
<HttpsPort>47984</HttpsPort>
<ExternalPort>47989</ExternalPort>
<MaxLumaPixelsHEVC>1869449984</MaxLumaPixelsHEVC>
<mac>00:00:00:00:00:00</mac>
<LocalIP>127.0.0.1</LocalIP>
<ServerCodecModeSupport>259</ServerCodecModeSupport>
<PairStatus>0</PairStatus>
<currentgame>0</currentgame>
<state>SUNSHINE_SERVER_FREE</state>
</root>
"""


class Sunshine(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urlparse(self.path).path
        print(f"request {path}", flush=True)
        if path == "/pair":
            time.sleep(600)
        body = SERVERINFO.encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/xml")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


ThreadingHTTPServer(("127.0.0.1", 47989), Sunshine).serve_forever()
