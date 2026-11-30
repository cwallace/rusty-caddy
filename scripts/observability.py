#!/usr/bin/env python3
"""Check JSON request logs and numeric shutdown counters without an admin API."""
import argparse
import json
from pathlib import Path
from compatibility import ROOT, request, running


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rusty-caddy", type=Path, default=ROOT / "target/debug/rusty-caddy")
    args = parser.parse_args()
    routes = [{"handle": [{"handler": "static_response", "body": "ok"}]}]
    with running(args.rusty_caddy.resolve(), routes, extra_args=("--access-log", "--log-json"), details=True) as (port, process, logs):
        for path in ["/one?secret=value", "/two"]:
            assert request(port, {"path": path})["status"] == 200
        process.terminate()
        process.wait(timeout=12)
        logs.seek(0)
        # Human startup address lines are stdout; tracing JSON is on stderr.
        entries = [json.loads(line) for line in logs.read().decode().splitlines() if line.startswith("{")]
        access = [entry["fields"] for entry in entries if entry.get("target") == "rusty_caddy::access"]
        assert [entry["path"] for entry in access] == ["/one", "/two"]
        assert all(entry["status"] == 200 and isinstance(entry["handler_duration_us"], int) for entry in access)
        summary = next(entry["fields"] for entry in entries if entry["fields"]["message"] == "HTTP runtime stopped")
        assert summary["requests"] == 2 and summary["active_connections"] == 0
        assert isinstance(summary["accepted_connections"], int)
    print("PASS JSON access logs and shutdown counters")


if __name__ == "__main__":
    main()
