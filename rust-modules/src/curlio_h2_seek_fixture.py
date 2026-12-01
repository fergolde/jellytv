"""A loopback TLS/HTTP/2 media server for curlio's seek test; never contacts an external service.

It answers requests in arrival order, whichever connection they come on: the first from byte 0,
every later one from the offset given as argv[2], each a 206 whose bytes are `position % 251`
and whose body is left open (no END_STREAM), as a long media response is. When the test writes a
line to stdin it prints `{"connections": n, "requests": [connection index per request]}`.

Frames follow RFC 9113; response headers are HPACK literals without indexing on static-table
names (RFC 7541: :status 8, content-length 28, content-range 30), with no Huffman coding and no
dynamic table. The request headers are never decoded: the order of requests is the plan. A tiny
test peer, not an HTTP/2 server. Its ephemeral certificate is trusted only through the test's
CAINFO override.
"""
import json
import os
import socket
import ssl
import subprocess
import sys
import tempfile
import threading

TOTAL = int(sys.argv[1])
SEEK = int(sys.argv[2])
lock = threading.Lock()
requests = []  # connection index of each request, in arrival order
connections = [0]


def frame(kind, flags, stream, payload=b""):
    return len(payload).to_bytes(3, "big") + bytes((kind, flags)) + stream.to_bytes(4, "big") + payload


def receive(sock, size):
    buf = bytearray()
    while len(buf) < size:
        part = sock.recv(size - len(buf))
        if not part:
            return None
        buf.extend(part)
    return bytes(buf)


def literal(index, value):
    """Literal header field without indexing, indexed name (4-bit prefix), plain string value."""
    head = bytes((index,)) if index < 15 else bytes((15, index - 15))
    raw = value.encode("ascii")
    return head + bytes((len(raw),)) + raw


def respond(peer, stream, start):
    headers = (literal(8, "206") + literal(28, str(TOTAL - start))
               + literal(30, "bytes %d-%d/%d" % (start, TOTAL - 1, TOTAL)))
    peer.sendall(frame(1, 4, stream, headers))  # HEADERS, END_HEADERS, no END_STREAM
    # 48 KiB, inside the default 64 KiB windows, in 16 KiB DATA frames; the body stays open.
    for at in range(start, start + 48 * 1024, 16 * 1024):
        peer.sendall(frame(0, 0, stream, bytes((p % 251) for p in range(at, at + 16 * 1024))))


def serve(raw, context, index):
    try:
        with context.wrap_socket(raw, server_side=True) as peer:
            peer.settimeout(10)
            if peer.selected_alpn_protocol() != "h2":
                return
            if receive(peer, 24) != b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n":
                return
            peer.sendall(frame(4, 0, 0))  # server SETTINGS
            while True:
                header = receive(peer, 9)
                if header is None:
                    return
                length = int.from_bytes(header[:3], "big")
                payload = receive(peer, length) if length else b""
                if payload is None:
                    return
                kind, flags = header[3], header[4]
                stream = int.from_bytes(header[5:], "big") & 0x7FFFFFFF
                if kind == 4 and not flags & 1:
                    peer.sendall(frame(4, 1, 0))  # SETTINGS acknowledgement
                elif kind == 6 and not flags & 1:
                    peer.sendall(frame(6, 1, 0, payload))  # PING acknowledgement
                elif kind == 7:
                    return  # GOAWAY
                elif kind == 1 and stream:
                    with lock:
                        first = not requests
                        requests.append(index)
                    respond(peer, stream, 0 if first else SEEK)
    except (OSError, ssl.SSLError):
        return


def main():
    with tempfile.TemporaryDirectory(prefix="nj-h2-seek-") as tmp:
        cert = os.path.join(tmp, "cert.pem")
        key = os.path.join(tmp, "key.pem")
        config = os.path.join(tmp, "openssl.cnf")
        with open(config, "w", encoding="ascii") as output:
            output.write("[req]\nprompt=no\ndistinguished_name=dn\nx509_extensions=ext\n"
                         "[dn]\nCN=synthetic-loopback\n[ext]\nsubjectAltName=IP:127.0.0.1\n"
                         "basicConstraints=critical,CA:TRUE\n")
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                        "-days", "1", "-config", config, "-keyout", key, "-out", cert],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                       timeout=15)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        context.set_alpn_protocols(["h2"])
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(4)
        print(json.dumps({"port": listener.getsockname()[1], "ca": cert}), flush=True)

        def accept():
            while True:
                try:
                    raw, _ = listener.accept()
                except OSError:
                    return
                with lock:
                    index = connections[0]
                    connections[0] += 1
                threading.Thread(target=serve, args=(raw, context, index), daemon=True).start()

        threading.Thread(target=accept, daemon=True).start()
        sys.stdin.readline()
        with lock:
            print(json.dumps({"connections": connections[0], "requests": requests}), flush=True)
        listener.close()


if __name__ == "__main__":
    main()
