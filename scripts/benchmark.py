#!/usr/bin/env python3
"""Bounded open-loop smoke baseline; latency includes client scheduling/queue delay."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import http.client
import json
import os
from pathlib import Path
import platform
import subprocess
import threading
import time
from compatibility import ROOT, running


def process_stats(process):
    line = subprocess.check_output(["ps", "-p", str(process.pid), "-o", "rss=", "-o", "time="], text=True).split()
    parts = [float(part) for part in line[1].split(":")]
    seconds = sum(part * 60**index for index, part in enumerate(reversed(parts)))
    return {"rss_kib": int(line[0]), "cpu_seconds": seconds}


def load(port, seconds, rate, workers, path):
    local = threading.local()
    slots = threading.Semaphore(workers * 8)
    connections, futures = [], []
    dropped = 0
    started = time.perf_counter()

    def execute(scheduled):
        try:
            if not hasattr(local, "connection"):
                local.connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
                connections.append(local.connection)
            local.connection.request("GET", path, headers={"Host": "example.test"})
            response = local.connection.getresponse()
            body = response.read()
            return (time.perf_counter() - scheduled) * 1000, response.status == 200 and body == b"ok"
        except (OSError, http.client.HTTPException):
            local.connection.close()
            return (time.perf_counter() - scheduled) * 1000, False
        finally:
            slots.release()

    with ThreadPoolExecutor(max_workers=workers) as pool:
        for index in range(int(seconds * rate)):
            scheduled = started + index / rate
            delay = scheduled - time.perf_counter()
            if delay > 0:
                time.sleep(delay)
            if slots.acquire(blocking=False):
                futures.append(pool.submit(execute, scheduled))
            else:
                dropped += 1
        values = [future.result() for future in futures]
    elapsed = time.perf_counter() - started
    for connection in connections:
        connection.close()
    latencies = sorted(latency for latency, _ in values)

    def percentile(fraction):
        return latencies[min(len(latencies)-1, int((len(latencies)-1)*fraction))] if latencies else None

    return {"offered_requests": int(seconds*rate), "completed_requests": len(values), "errors": sum(not ok for _, ok in values), "dropped_client_arrivals": dropped,
            "elapsed_seconds": elapsed, "completed_per_second": len(values)/elapsed,
            "latency_ms_including_client_queue": {"p50":percentile(.5), "p95":percentile(.95), "p99":percentile(.99), "p999":percentile(.999)}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--caddy", type=Path, required=True)
    parser.add_argument("--rusty-caddy", type=Path, default=ROOT / "target/release/rusty-caddy")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=5)
    parser.add_argument("--rate", type=int, default=100)
    parser.add_argument("--workers", type=int, default=16)
    parser.add_argument("--repetitions", type=int, default=3)
    args = parser.parse_args()
    if not (1 <= args.workers <= 256 and 1 <= args.rate <= 10000 and 1 <= args.seconds <= 600 and args.rate*args.seconds <= 100000 and 1 <= args.repetitions <= 10):
        raise SystemExit("Invalid or excessive load settings")
    source = hashlib.sha256()
    for path in sorted(list((ROOT / "crates").rglob("*.rs")) + list((ROOT / "crates").rglob("Cargo.toml")) + [ROOT / "Cargo.toml", ROOT / "Cargo.lock"]):
        source.update(str(path.relative_to(ROOT)).encode())
        source.update(path.read_bytes())
    binaries = {"caddy": args.caddy.resolve(), "rusty_caddy_release": args.rusty_caddy.resolve()}
    version = subprocess.check_output([str(binaries["caddy"]), "version"], text=True).strip()
    if version.split()[0] != "v2.11.9":
        raise SystemExit("Benchmark reference must be Caddy v2.11.9")
    cpu_model = platform.processor()
    if platform.system() == "Darwin":
        cpu_model = subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip()
    report = {"created_utc": datetime.now(timezone.utc).isoformat(), "source_tree_sha256": source.hexdigest(),
              "base_commit": subprocess.check_output(["git","rev-parse","HEAD"], cwd=ROOT, text=True).strip(),
              "environment": {"os":platform.platform(), "machine":platform.machine(), "cpu_model":cpu_model, "logical_cpus":os.cpu_count(), "python":platform.python_version(), "rust_toolchain":(ROOT/"rust-toolchain.toml").read_text()},
              "reference_version":version, "binary_sha256": {name:hashlib.sha256(binary.read_bytes()).hexdigest() for name,binary in binaries.items()},
              "settings":vars(args) | {"caddy":str(args.caddy), "rusty_caddy":str(args.rusty_caddy), "output":str(args.output)}, "results":[]}
    for workload in ["literal", "routing"]:
        route = {"handle":[{"handler":"static_response","body":"ok"}]}
        if workload == "routing":
            route["match"] = [{"host":["*.test"],"path":["/api/*/info"],"method":["GET"]}]
        for repetition in range(args.repetitions):
            # Alternate order to reduce systematic warm-cache/order effects.
            items = list(binaries.items())
            if repetition % 2: items.reverse()
            for name, binary in items:
                with running(binary, [route], details=True) as (port, process, _logs):
                    load(port, 1, args.rate, args.workers, "/api/user/info")
                    before = process_stats(process)
                    result = load(port, args.seconds, args.rate, args.workers, "/api/user/info")
                    after = process_stats(process)
                    result.update({"binary":name, "workload":workload, "repetition":repetition+1, "cpu_seconds_during_load_sample":max(0,after["cpu_seconds"]-before["cpu_seconds"]), "rss_kib_before_after":[before["rss_kib"],after["rss_kib"]]})
                    report["results"].append(result)
                    print(name, workload, repetition+1, "errors", result["errors"], "p99_ms", round(result["latency_ms_including_client_queue"]["p99"],3))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, default=str)+"\n")
    if any(result["errors"] or result["dropped_client_arrivals"] for result in report["results"]):
        raise SystemExit("Baseline had errors or dropped arrivals; inspect report")


if __name__ == "__main__":
    main()
