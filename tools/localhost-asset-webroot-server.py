#!/usr/bin/env python3
import gzip
import io
import json
import struct
from urllib.parse import parse_qsl
import mimetypes
import os
import re
import socket
import sys
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from functools import lru_cache

ROOT = os.path.abspath(
    os.path.join(os.path.dirname(__file__), '..', 'data', 'asset-store')
)
DEFAULT_PORT = 18715  # outside Windows' dynamic range (49152-65535), where WinNAT reserves blocks at will
BIND_FAILED = 3  # exit code the server watcher in tools/build/build.ts reads


def configured_endpoint():
    # One source: ASSET_CDN_URL in the server's resources.txt gives the port, and its host decides who may connect:
    # a loopback host (the default) binds loopback only; any other host (tools/test_server.sh --lan writes the
    # machine's LAN address) binds every interface, since clients on other machines fetch from that address.
    config = os.path.join(
        os.path.dirname(__file__), '..',
        os.environ.get('SERVER_CONFIG_DIR') or 'config/example', 'resources.txt',
    )
    try:
        with open(config) as f:
            for line in f:
                m = re.match(r'\s*ASSET_CDN_URL\s+https?://([^/:\s]+):(\d+)', line)
                if m:
                    loopback = m.group(1).lower() in ('localhost', '127.0.0.1')
                    return ('127.0.0.1' if loopback else '0.0.0.0'), int(m.group(2))
    except OSError:
        pass
    return '127.0.0.1', DEFAULT_PORT


COMPRESSIBLE_EXTENSIONS = {
    '.css', '.html', '.js', '.json', '.map', '.svg', '.txt', '.xml',
}


@lru_cache(maxsize=1024)
def compressed_file(path, modified, size):
    del modified, size
    with open(path, 'rb') as source:
        return gzip.compress(source.read(), compresslevel=6, mtime=0)


class AssetHTTPServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def get_request(self):
        request, address = super().get_request()
        request.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        return request, address


def session_snapshot(port):
    """Ask the Rust connection task. No login, DM callback or log scraping."""
    body = bytes(5) + b'?rustydream/session\0'
    with socket.create_connection(('127.0.0.1', port), timeout=1) as conn:
        conn.sendall(struct.pack('!HH', 0x83, len(body)) + body)
        with conn.makefile('rb') as stream:
            header = stream.read(4)
            if len(header) != 4:
                raise ValueError('missing session reply')
            kind, size = struct.unpack('!HH', header)
            if kind != 0x83 or not 3 <= size <= 512:
                raise ValueError('invalid session reply')
            data = stream.read(size)
            if len(data) != size or data[0] != 6 or data[-1] != 0:
                raise ValueError('invalid session snapshot')
            fields = dict(parse_qsl(data[1:-1].decode('ascii'), strict_parsing=True))
            return {key: int(fields[key]) for key in ('revision', 'phase', 'accepting', 'players')}


class CORSRequestHandler(SimpleHTTPRequestHandler):
    # The old helper inherited HTTP/1.0, forcing a fresh TCP connection for every
    # code-split UI chunk. Persistent HTTP/1.1 matches production webroot hosting.
    protocol_version = 'HTTP/1.1'

    def log_request(self, code='-', size='-'):
        # Every chunk is a request; the log (build.ts ServerTarget) keeps errors only.
        pass

    def end_headers(self):
        self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Access-Control-Allow-Methods', 'GET, HEAD, OPTIONS')
        self.send_header('Timing-Allow-Origin', '*')
        self.send_header('Cache-Control', 'no-store' if self.path in ('/session.json', '/session.html') else 'public, max-age=31536000, immutable')
        return super().end_headers()

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header('Content-Length', '0')
        self.end_headers()

    def send_head(self):
        if HOST == '127.0.0.1' and os.environ.get('BWORLD_SESSION_GATE') == '1' and self.path in ('/session.json', '/session.html'):
            port = int(os.environ['BWORLD_PORT'])
            if self.path == '/session.html':
                with open(os.path.join(os.path.dirname(__file__), 'session.html'), 'rb') as page:
                    data = page.read().replace(b'__PORT__', str(port).encode('ascii'))
                media = 'text/html; charset=utf-8'
            else:
                try:
                    state = session_snapshot(port)
                except (OSError, ValueError, KeyError):
                    state = {'accepting': 0, 'phase': 0, 'players': 0, 'revision': 0}
                data = json.dumps(state).encode('ascii')
                media = 'application/json'
            self.send_response(200)
            self.send_header('Content-Type', media)
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            return io.BytesIO(data)
        path = self.translate_path(self.path)
        accepts_gzip = 'gzip' in self.headers.get('Accept-Encoding', '').lower()
        extension = os.path.splitext(path)[1].lower()
        if (
            accepts_gzip
            and extension in COMPRESSIBLE_EXTENSIONS
            and os.path.isfile(path)
        ):
            stat = os.stat(path)
            compressed = compressed_file(path, stat.st_mtime_ns, stat.st_size)
            self.send_response(200)
            self.send_header(
                'Content-Type',
                mimetypes.guess_type(path)[0] or 'application/octet-stream',
            )
            self.send_header('Content-Encoding', 'gzip')
            self.send_header('Vary', 'Accept-Encoding')
            self.send_header('Content-Length', str(len(compressed)))
            self.send_header(
                'Last-Modified', self.date_time_string(stat.st_mtime)
            )
            self.end_headers()
            return io.BytesIO(compressed)
        return super().send_head()


os.makedirs(ROOT, exist_ok=True)
os.chdir(ROOT)
HOST, PORT = configured_endpoint()
print(f'asset webroot: serving {ROOT} on {HOST}:{PORT}', flush=True)
try:
    httpd = AssetHTTPServer((HOST, PORT), CORSRequestHandler)
except OSError as error:
    print(f'asset webroot: cannot bind {HOST}:{PORT}: {error}', flush=True)
    sys.exit(BIND_FAILED)
try:
    httpd.serve_forever()
except KeyboardInterrupt:
    pass
finally:
    httpd.server_close()
