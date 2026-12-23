#!/usr/bin/env python3
"""Hand out the web version on this computer: rust/web/serve.py [FOLDER] [PORT]."""
import http.server
import pathlib
import sys

FOLDER = sys.argv[1] if len(sys.argv) > 1 else str(pathlib.Path(__file__).resolve().parent.parent / "dist/web")
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8377


class Files(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args):
        super().__init__(*args, directory=FOLDER)

    def end_headers(self):
        # what a browser asks for before it gives a page several threads
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Files).serve_forever()
