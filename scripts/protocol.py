#!/usr/bin/env python3
"""Differential socket tests for Caddy-compatible limits and HTTP/1 reuse."""
import argparse
import http.client
from pathlib import Path
import socket
import time
from compatibility import ROOT, running

ROUTES = [{"handle": [{"handler": "static_response", "body": "ok"}]}]


def status(port, payload):
    with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
        stream.sendall(payload)
        response = http.client.HTTPResponse(stream)
        response.begin()
        return response.status


def read_response(reader):
    line = reader.readline(8192)
    if not line:
        raise AssertionError("connection closed before response")
    code = int(line.split()[1])
    headers = {}
    while True:
        line = reader.readline(65536)
        if line == b"\r\n":
            break
        if not line:
            raise AssertionError("truncated headers")
        name, value = line.split(b":", 1)
        headers[name.lower()] = value.strip()
    length = int(headers.get(b"content-length", b"0"))
    return code, reader.read(length)


def closed(stream, timeout=2):
    stream.settimeout(timeout)
    prefix = b""
    try:
        while True:
            block = stream.recv(65536)
            if not block:
                break
            prefix = (prefix + block)[:4096]
    except ConnectionResetError:
        pass
    except socket.timeout as error:
        raise AssertionError("connection survived its deadline") from error
    return prefix


def check(binary):
    results = []
    with running(binary, ROUTES, {"max_header_bytes": 1024}) as port:
        for size in [100, 4096, 5000, 5100, 5120, 6000, 16000]:
            payload = b"GET / HTTP/1.1\r\nHost: example.test\r\nX-Fill: " + b"a"*size + b"\r\nConnection: close\r\n\r\n"
            results.append((f"header size {size}", status(port, payload)))
        for name, payload in [
            ("conflicting lengths", b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nxx"),
            ("invalid header name", b"GET / HTTP/1.1\r\nHost: test\r\nBad Name: x\r\n\r\n"),
            ("invalid URI escape", b"GET /bad%zz HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n"),
            ("missing host", b"GET / HTTP/1.1\r\nConnection: close\r\n\r\n"),
            ("duplicate host", b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\nConnection: close\r\n\r\n"),
            ("space in host", b"GET / HTTP/1.1\r\nHost: bad host\r\nConnection: close\r\n\r\n"),
            ("slash in host", b"GET / HTTP/1.1\r\nHost: bad/host\r\nConnection: close\r\n\r\n"),
            ("empty required host", b"GET / HTTP/1.1\r\nHost:\r\nConnection: close\r\n\r\n"),
            ("non-ASCII wire host", b"GET / HTTP/1.1\r\nHost: \xc3\xa9.example\r\nConnection: close\r\n\r\n"),
            ("unread Expect continue upload", b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 10\r\nExpect: 100-continue\r\n\r\n"),
        ]:
            results.append((name, status(port, payload)))

    for framing, body in [
        (b"Content-Length: 5\r\n", b"hello"),
        (b"Transfer-Encoding: chunked\r\n", b"5\r\nhello\r\n0\r\n\r\n"),
    ]:
        with running(binary, ROUTES) as port:
            with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
                stream.sendall(b"POST / HTTP/1.1\r\nHost: test\r\n" + framing + b"\r\n" + body + b"GET /next HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
                with stream.makefile("rb") as reader:
                    results.append((framing.decode().strip(), [read_response(reader), read_response(reader)]))
                closed(stream)

    with running(binary, ROUTES, {"read_header_timeout": "250ms", "idle_timeout": "1s"}) as port:
        with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
            stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\nX-Slow:")
            time.sleep(0.15)
            stream.sendall(b" still incomplete")
            closed(stream)
            results.append(("header deadline does not reset on progress", "closed"))

    with running(binary, ROUTES, {"read_header_timeout": "800ms", "idle_timeout": "100ms"}) as port:
        with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
            time.sleep(0.2)
            stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
            with stream.makefile("rb") as reader:
                results.append(("initial request uses header timeout", read_response(reader)))

    with running(binary, ROUTES, {"read_header_timeout": "100ms", "idle_timeout": "500ms"}) as port:
        with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
            stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\n\r\n")
            with stream.makefile("rb") as reader:
                first = read_response(reader)
                time.sleep(0.2)
                stream.sendall(b"GET /next HTTP/1.1\r\nHost: test\r\n\r\n")
                second = read_response(reader)
                results.append(("idle wait is independent from header deadline", [first, second]))
                closed(stream)
                results.append(("keepalive idle deadline", "closed"))

    with running(binary, ROUTES, {"read_header_timeout": "100ms", "idle_timeout": "1s"}) as port:
        with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
            stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\n\r\n")
            with stream.makefile("rb") as reader:
                read_response(reader)
                stream.sendall(b"GET ")
                closed(stream)
                results.append(("subsequent partial header deadline", "closed"))

    for field in ["read_timeout", "read_idle_timeout"]:
        with running(binary, ROUTES, {field: "250ms"}) as port:
            with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
                stream.sendall(b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 10\r\n\r\nx")
                response = closed(stream)
                results.append((f"stalled upload {field}", (int(response.split()[1]), response.split(b"\r\n\r\n", 1)[1])))

    for field in ["write_timeout", "write_idle_timeout"]:
        large = [{"handle": [{"handler": "static_response", "body": "x" * 600000}]}]
        with running(binary, large, {field: "250ms"}) as port:
            with socket.socket() as stream:
                stream.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
                stream.settimeout(3)
                stream.connect(("127.0.0.1", port))
                stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\n\r\n" * 100)
                time.sleep(0.8)
                closed(stream, timeout=4)
                results.append((f"stalled response {field}", "closed"))
    with running(binary, ROUTES, {"write_idle_timeout": "100ms", "idle_timeout": "1s"}) as port:
        with socket.create_connection(("127.0.0.1", port), timeout=3) as stream:
            stream.sendall(b"GET / HTTP/1.1\r\nHost: test\r\n\r\n")
            with stream.makefile("rb") as reader:
                first = read_response(reader)
                time.sleep(0.2)
                stream.sendall(b"GET /next HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
                results.append(("write-stall timeout does not bound keepalive idle wait", [first, read_response(reader)]))
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--caddy", type=Path, required=True)
    parser.add_argument("--rusty-caddy", type=Path, default=ROOT / "target/debug/rusty-caddy")
    args = parser.parse_args()
    expected = check(args.caddy.resolve())
    actual = check(args.rusty_caddy.resolve())
    for reference, candidate in zip(expected, actual, strict=True):
        if reference != candidate:
            raise AssertionError(f"Caddy: {reference}\nRust: {candidate}")
        print("PASS", reference[0])
    print(f"{len(actual)} socket comparisons passed")


if __name__ == "__main__":
    main()
