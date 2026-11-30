#!/usr/bin/env python3
"""Compare observable HTTP behavior with a pinned, separately running Caddy."""

import argparse
from contextlib import contextmanager
import http.client
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
VERSION = "v2.11.9"


@contextmanager
def running(binary, routes, server_settings=None, extra_args=(), details=False):
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    config = {
        "admin": {"disabled": True},
        "apps": {"http": {"servers": {"compatibility": {
            "listen": [f"127.0.0.1:{port}"],
            "automatic_https": {"disable": True},
            "routes": routes,
        }}}},
    }
    config["apps"]["http"]["servers"]["compatibility"].update(server_settings or {})
    with tempfile.TemporaryDirectory(prefix="rusty-caddy-compat-") as directory:
        path = Path(directory) / "config.json"
        path.write_text(json.dumps(config), encoding="utf-8")
        with tempfile.TemporaryFile(mode="w+b") as logs:
            process = subprocess.Popen(
                [str(binary), "run", "--config", str(path), *extra_args],
                stdout=logs, stderr=logs, cwd=directory,
                env={**os.environ, "RUST_LOG": "info", "XDG_CONFIG_HOME": str(Path(directory) / "config"), "XDG_DATA_HOME": str(Path(directory) / "data")},
            )
            try:
                deadline = time.monotonic() + 10
                while True:
                    if process.poll() is not None:
                        logs.seek(0)
                        raise RuntimeError(logs.read().decode(errors="replace"))
                    try:
                        with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                            break
                    except OSError:
                        if time.monotonic() >= deadline:
                            raise TimeoutError(f"{binary} did not start")
                        time.sleep(0.02)
                yield (port, process, logs) if details else port
            finally:
                if process.poll() is None:
                    process.terminate()
                try:
                    process.wait(timeout=12)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)
                    raise RuntimeError(f"{binary} failed to shut down")
                if process.returncode != 0:
                    logs.seek(0)
                    raise RuntimeError(f"{binary} exited {process.returncode}:\n{logs.read().decode(errors='replace')}")


def request(port, case):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        connection.request(case.get("method", "GET"), case.get("path", "/"), body=case.get("body"), headers=case.get("request_headers", {}))
        response = connection.getresponse()
        # Server identity, Date, and HTTP framing are intentionally excluded.
        selected = {name.lower() for name in case.get("headers", [])} | {"content-type"}
        headers = {}
        for name, value in response.getheaders():
            name = name.lower()
            if name in selected:
                headers.setdefault(name, []).append(value)
        return {"status": response.status, "body": response.read().hex(), "headers": headers}
    finally:
        connection.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--caddy", type=Path, required=True)
    parser.add_argument("--rusty-caddy", type=Path, default=ROOT / "target/debug/rusty-caddy")
    args = parser.parse_args()
    caddy, rusty = args.caddy.resolve(), args.rusty_caddy.resolve()
    version = subprocess.check_output([str(caddy), "version"], text=True, timeout=5).split()[0]
    if version != VERSION:
        raise SystemExit(f"Expected Caddy {VERSION}, found {version}")
    fixtures = []
    for fixture_file in sorted((ROOT / "tests/compatibility").glob("*.json")):
        fixtures.extend(json.loads(fixture_file.read_text()))
    count = 0
    for fixture in fixtures:
        settings = fixture.get("server", {})
        with running(caddy, fixture["routes"], settings) as reference, running(rusty, fixture["routes"], settings) as candidate:
            for case in fixture["requests"]:
                expected, actual = request(reference, case), request(candidate, case)
                if actual != expected:
                    raise AssertionError(f"{fixture['name']} {case}:\nCaddy: {expected}\nRust:  {actual}")
                count += 1
                print(f"PASS {fixture['name']} {case.get('method', 'GET')} {case.get('path', '/')}")
    print(f"{count} compatibility requests passed against Caddy {VERSION}")


if __name__ == "__main__":
    main()
