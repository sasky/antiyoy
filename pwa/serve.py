#!/usr/bin/env python3
"""Serve pwa/dist on 127.0.0.1:${PORT:-8080}, brotli-aware (python 3.9 compatible)."""
import http.server
import os
import posixpath

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dist")
TYPES = {
    ".wasm": "application/wasm",
    ".webmanifest": "application/manifest+json",
    ".glb": "model/gltf-binary",
    ".js": "text/javascript",
    ".mjs": "text/javascript",
    ".html": "text/html; charset=utf-8",
    ".json": "application/json",
    ".png": "image/png",
    ".svg": "image/svg+xml",
}


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=ROOT, **kwargs)

    def guess_type(self, path):
        ext = posixpath.splitext(path)[1].lower()
        return TYPES.get(ext) or super().guess_type(path)

    def send_head(self):
        path = self.translate_path(self.path)
        br = path + ".br"
        self._br = False
        if "br" in self.headers.get("Accept-Encoding", "") and os.path.isfile(br):
            self._br = True
            ctype = self.guess_type(path)
            try:
                f = open(br, "rb")
            except OSError:
                self.send_error(404)
                return None
            fs = os.fstat(f.fileno())
            self.send_response(200)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Encoding", "br")
            self.send_header("Content-Length", str(fs.st_size))
            self.send_header("Vary", "Accept-Encoding")
            self.end_headers()
            return f
        return super().send_head()

    def end_headers(self):
        if self.path.split("?")[0].startswith("/pkg/"):
            self.send_header("Cache-Control", "public, max-age=31536000, immutable")
        else:
            self.send_header("Cache-Control", "no-cache")
        super().end_headers()


if __name__ == "__main__":
    port = int(os.environ.get("PORT", "8080"))
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print("serving %s on http://127.0.0.1:%d" % (ROOT, port))
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
