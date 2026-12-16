"""Airflow card: serves page/index.html and forwards /af/<path> to the Airflow the card names.

Airflow's REST API sends no CORS headers, so the page cannot call it directly; this proxy runs on 127.0.0.1 only.
Usage: python -I server.py <port> <token>. Stdlib only.
"""
import hmac
import http.server
import json
import pathlib
import sys
import urllib.error
import urllib.request

PORT, TOKEN = int(sys.argv[1]), sys.argv[2]
PAGE = pathlib.Path(__file__).resolve().parent / "page" / "index.html"
HOSTS = {f"127.0.0.1:{PORT}", f"localhost:{PORT}"}


class NoRedirect(urllib.request.HTTPRedirectHandler):
    # A redirect would drop the method and body (a login page in front of the API): show it as is.
    def redirect_request(self, *a, **k):
        return None


OPENER = urllib.request.build_opener(NoRedirect)


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):  # the card refreshes every few seconds: no log line per request
        pass

    def reply(self, code, body=b"", ctype="text/plain; charset=utf-8", head=False):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if not head:
            self.wfile.write(body)

    def route(self, head=False):
        # A page of another site renamed to 127.0.0.1 (DNS rebinding) carries its own Host: refused.
        if self.headers.get("Host") not in HOSTS:
            return self.reply(403, b"forbidden")
        path = self.path.split("?", 1)[0]
        if path == "/health":
            return self.reply(200, b"ok", head=head)
        if path in ("/", "/index.html"):
            return self.reply(200, PAGE.read_bytes(), "text/html; charset=utf-8", head)
        if not path.startswith(("/af/api/", "/af/auth/token")):
            return self.reply(404, b"not found", head=head)
        # The page's token (from the card's address) and the Airflow address: a custom header, so another site's
        # page cannot send it without a CORS preflight this server never answers.
        if not hmac.compare_digest(self.headers.get("X-Ork-Token", ""), TOKEN):
            return self.reply(421, b"wrong card token")  # 421: the page knows it is this server's, not Airflow's
        base = self.headers.get("X-Airflow", "").rstrip("/")
        if not base.startswith(("http://", "https://")):
            return self.reply(400, json.dumps({"detail": "endereço do Airflow inválido"}).encode(), "application/json")
        size = int(self.headers.get("Content-Length") or 0)
        data = self.rfile.read(size) if size else None
        headers = {k: self.headers[k] for k in ("Authorization", "Content-Type", "Accept") if self.headers.get(k)}
        req = urllib.request.Request(base + self.path[3:], data=data, headers=headers, method=self.command)
        try:
            with OPENER.open(req, timeout=30) as r:
                code, ctype, body = r.status, r.headers.get("Content-Type", "application/json"), r.read()
        except urllib.error.HTTPError as e:
            code, ctype, body = e.code, e.headers.get("Content-Type", "text/plain"), e.read()
        except Exception as e:  # unreachable host, TLS, timeout
            code, ctype, body = 502, "application/json", json.dumps({"detail": f"sem resposta do Airflow: {e}"}).encode()
        self.reply(code, body, ctype, head)

    def do_HEAD(self):
        self.route(head=True)

    do_GET = do_POST = do_PATCH = do_DELETE = route


if __name__ == "__main__":
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    srv.daemon_threads = True
    srv.serve_forever()
