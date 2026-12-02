#!/usr/bin/env python3
"""A synthetic Live TV source for testing the Live TV client against a real Jellyfin server.

Serves, over plain HTTP on one address:

  /channels.m3u      an M3U tuner playlist (Jellyfin: Live TV > Tuner Devices > M3U Tuner)
  /guide.xml         an XMLTV guide for the channels, ±1 day around now, regenerated per request
                     (Jellyfin: Live TV > TV Guide Data Providers > XMLTV)
  /logo/<n>.png      a channel logo
  /stream/<n>.ts     an ENDLESS MPEG-TS stream, encoded live by ffmpeg for as long as the client
                     reads; every request gets its own encoder, so a tuner open is a fresh stream

Every channel is generated (ffmpeg's testsrc2 pattern with the channel's name and the wall clock
burnt in, and a sine tone per channel), so nothing here is broadcast content and nothing contacts an
external service. The channels differ in codec, the way real tuners do, to exercise each playback
route: H.264/AAC (direct play), H.264/AC-3 5.1, and MPEG-2/MP2 as DVB broadcasts it (which the
television cannot decode, so the server must convert it).

Bind it to an address the Jellyfin server can reach and nothing else: for a server in Docker, the
bridge gateway (`docker inspect` names it as the network's Gateway), not 0.0.0.0. `--check` probes one stream and exits.
"""
import argparse
import datetime as dt
import http.server
import shutil
import socketserver
import struct
import subprocess
import sys
import zlib
from xml.sax.saxutils import escape

FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"

# (number, name, video args, audio args, audio channels, tone Hz, logo RGB)
CHANNELS = [
    ("1", "NJ Test One", ["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency",
                          "-s", "1280x720", "-r", "25", "-g", "50", "-b:v", "2500k", "-pix_fmt", "yuv420p"],
     ["-c:a", "aac", "-b:a", "128k"], 2, 440, (200, 40, 40)),
    ("2", "NJ Test Two HD", ["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency",
                             "-s", "1920x1080", "-r", "25", "-g", "50", "-b:v", "5000k", "-pix_fmt", "yuv420p"],
     ["-c:a", "ac3", "-b:a", "384k"], 6, 660, (40, 160, 40)),
    ("3", "NJ Test Three DVB", ["-c:v", "mpeg2video", "-s", "720x576", "-r", "25", "-g", "12",
                                "-b:v", "4000k", "-pix_fmt", "yuv420p"],
     ["-c:a", "mp2", "-b:a", "192k"], 2, 880, (40, 60, 200)),
]

SHOWS = ["Morning Pattern", "Test Card Hour", "The Tone Show", "Bars After Dark", "Signal Check"]


def png(rgb, size=128):
    """A solid square PNG, no imaging library needed."""
    raw = b"".join(b"\x00" + bytes(rgb) * size for _ in range(size))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def m3u(base):
    lines = ["#EXTM3U"]
    for num, name, *_rest, rgb in CHANNELS:
        lines.append(f'#EXTINF:-1 tvg-id="nj{num}" tvg-chno="{num}" tvg-name="{name}" '
                     f'tvg-logo="{base}/logo/{num}.png" group-title="NJ Test",{name}')
        lines.append(f"{base}/stream/{num}.ts")
    return "\n".join(lines) + "\n"


def xmltv():
    now = dt.datetime.now(dt.timezone.utc).replace(minute=0, second=0, microsecond=0)
    start = now - dt.timedelta(days=1)
    fmt = "%Y%m%d%H%M%S +0000"
    out = ['<?xml version="1.0" encoding="UTF-8"?>', '<tv generator-info-name="nj-livetv-fixture">']
    for num, name, *_rest in CHANNELS:
        out.append(f'  <channel id="nj{num}"><display-name>{escape(name)}</display-name></channel>')
    for ci, (num, *_rest) in enumerate(CHANNELS):
        t, i = start, 0
        while t < now + dt.timedelta(days=1):
            length = dt.timedelta(minutes=30 if (i + ci) % 3 else 60)
            show = SHOWS[(i + ci) % len(SHOWS)]
            out.append(f'  <programme start="{t.strftime(fmt)}" stop="{(t + length).strftime(fmt)}" '
                       f'channel="nj{num}"><title lang="en">{escape(show)}</title>'
                       f'<desc lang="en">Synthetic programme {i} on channel {num}.</desc>'
                       f'<category lang="en">{"News" if i % 4 == 0 else "Documentary"}</category></programme>')
            t, i = t + length, i + 1
    out.append("</tv>")
    return "\n".join(out) + "\n"


def encoder(num):
    _n, name, vargs, aargs, achans, tone, _rgb = next(c for c in CHANNELS if c[0] == num)
    text = (f"drawtext=fontfile={FONT}:fontsize=48:fontcolor=white:box=1:boxcolor=black@0.6:"
            f"x=40:y=40:text='{name}  %{{localtime\\:%H\\\\\\:%M\\\\\\:%S}}'")
    layout = "5.1" if achans == 6 else "stereo"
    return ["ffmpeg", "-hide_banner", "-loglevel", "error", "-re",
            "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=25",
            "-f", "lavfi", "-i", f"sine=frequency={tone}:sample_rate=48000",
            "-filter_complex", f"[0:v]{text}[v];[1:a]aformat=channel_layouts={layout}[a]",
            "-map", "[v]", "-map", "[a]", *vargs, *aargs,
            "-f", "mpegts", "-mpegts_flags", "+resend_headers", "pipe:1"]


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"  # an endless body ends when the connection does

    def log_message(self, fmt, *args):
        sys.stderr.write("fixture: %s %s\n" % (self.address_string(), fmt % args))

    def reply(self, body, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        base = f"http://{self.headers.get('Host', self.server.base)}"
        path = self.path.split("?", 1)[0]
        if path == "/channels.m3u":
            return self.reply(m3u(base).encode(), "audio/x-mpegurl")
        if path == "/guide.xml":
            return self.reply(xmltv().encode(), "application/xml")
        if path.startswith("/logo/") and path.endswith(".png"):
            num = path[6:-4]
            rgb = next((c[-1] for c in CHANNELS if c[0] == num), None)
            if rgb:
                return self.reply(png(rgb), "image/png")
        if path.startswith("/stream/") and path.endswith(".ts"):
            num = path[8:-3]
            if any(c[0] == num for c in CHANNELS):
                self.send_response(200)
                self.send_header("Content-Type", "video/mp2t")
                self.end_headers()
                if self.command == "HEAD":
                    return
                proc = subprocess.Popen(encoder(num), stdout=subprocess.PIPE)
                try:
                    shutil.copyfileobj(proc.stdout, self.wfile, 64 * 1024)
                except (BrokenPipeError, ConnectionResetError):
                    pass
                finally:
                    proc.kill()
                    proc.wait()
                return
        self.send_error(404)


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bind", required=True, help="address to listen on (one the server can reach)")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--check", action="store_true", help="probe channel 1 with ffprobe and exit")
    a = ap.parse_args()
    if a.check:
        url = f"http://{a.bind}:{a.port}/stream/1.ts"
        r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "stream=codec_name",
                            "-of", "csv=p=0", url], capture_output=True, text=True, timeout=30)
        print(r.stdout.strip() or r.stderr.strip())
        return r.returncode
    srv = Server((a.bind, a.port), Handler)
    srv.base = f"{a.bind}:{a.port}"
    print(f"fixture: serving http://{srv.base}/channels.m3u and /guide.xml", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    sys.exit(main())
