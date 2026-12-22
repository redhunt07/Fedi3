#!/usr/bin/env python3
"""Exercise signed-receipt response headers with an isolated nginx process."""

import tempfile, threading, subprocess, socket, time, json, urllib.request, urllib.error, re, sys
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Upstream(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("X-Fedi3-Forward-Receipt", "r" * 12000)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"ok")

    def log_message(self, *args):
        pass


upstream = ThreadingHTTPServer(("127.0.0.1", 0), Upstream)
threading.Thread(target=upstream.serve_forever, daemon=True).start()
sock = socket.socket()
sock.bind(("127.0.0.1", 0))
port = sock.getsockname()[1]
sock.close()
installer = (
    Path(sys.argv[1])
    if len(sys.argv) > 1
    else Path(__file__).resolve().with_name("install_yunohost.sh")
)
text = installer.read_text()
settings = []
for key in ["proxy_buffer_size", "proxy_buffers", "proxy_busy_buffers_size"]:
    match = re.search(r"(?m)^\s*" + key + r"\s+([^;]+);", text)
    if match is None:
        raise SystemExit("Missing nginx header-buffer setting: " + key)
    settings.append(key + " " + match.group(1) + ";")
result = {}
try:
    with tempfile.TemporaryDirectory(prefix="fedi3-nginx-header-test-") as name:
        root = Path(name)
        for phase, options in [
            (
                "before",
                "proxy_buffer_size 4k; proxy_buffers 4 4k; proxy_busy_buffers_size 8k;",
            ),
            ("after", " ".join(settings)),
        ]:
            config = f"pid {root}/nginx.pid; error_log {root}/{phase}.log; events {{ worker_connections 32; }} http {{ access_log off; server {{ listen 127.0.0.1:{port}; location / {{ proxy_pass http://127.0.0.1:{upstream.server_port}; proxy_buffering off; {options} }} }} }}"
            (root / "nginx.conf").write_text(config)
            process = subprocess.Popen(
                [
                    "nginx",
                    "-p",
                    str(root),
                    "-c",
                    str(root / "nginx.conf"),
                    "-g",
                    "daemon off;",
                ],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
            )
            try:
                for _ in range(50):
                    try:
                        response = urllib.request.urlopen(
                            "http://127.0.0.1:" + str(port), timeout=1
                        )
                        status = response.status
                        break
                    except urllib.error.HTTPError as error:
                        response = error
                        status = error.code
                        break
                    except Exception:
                        time.sleep(0.1)
                else:
                    raise RuntimeError("Isolated nginx did not start")
                body = response.read()
                result[phase] = {
                    "status": status,
                    "receipt_header_bytes": len(
                        response.headers.get("X-Fedi3-Forward-Receipt", "")
                    ),
                }
                if phase == "after":
                    assert (
                        status == 200
                        and body == b"ok"
                        and result[phase]["receipt_header_bytes"] == 12000
                    )
                else:
                    assert status == 502
            finally:
                process.terminate()
                process.communicate(timeout=10)
            if phase == "before":
                assert (
                    "upstream sent too big header" in (root / "before.log").read_text()
                )
finally:
    upstream.shutdown()
    upstream.server_close()
print(json.dumps(result))
