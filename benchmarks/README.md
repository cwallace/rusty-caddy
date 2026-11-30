# Routing/resource smoke baseline

`routing-resource-baseline.json` records the initial optimized Rust and Caddy v2.11.9 observations. It includes binary hashes, a hash of Rust source/manifests/lockfile, source base commit, toolchain, OS/CPU, offered load, errors, scheduler-inclusive latency, sampled process CPU time, and RSS before/after load. The source hash identifies the measured working tree even when it has not yet been committed.

Reproduce from the repository root on macOS/Linux with Python 3 and `ps`:

```sh
./scripts/cargo.sh build --release --locked
python3 scripts/benchmark.py --caddy .tools/caddy-v2.11.9 --output /tmp/rusty-caddy-baseline.json
```

Defaults are three repetitions of five measured seconds at 100 scheduled arrivals/second, with one second of warmup for each process. Workloads are a literal response and a combined host/path/method route. Execution order alternates between binaries. Each server runs in isolated temporary directories on loopback, without access logging.

The driver schedules arrivals independently of response completion. Sixteen client workers and a bounded pending queue cap client resources. Latency starts at the scheduled arrival, including scheduling and queue delay; overload drops are counted explicitly. This avoids silently omitting queued time. Client scheduling/connection overhead is included in the figures.

These are low-load smoke observations on a shared workstation, not capacity tests or performance claims. Five-second samples are too small to infer meaningful p99.9 behavior. RSS is sampled before/after, not a peak measurement. Process CPU time has OS/`ps` precision limits. Longer runs, controlled hardware, realistic workload distributions, saturation tests, and a production-grade load generator remain necessary for performance qualification. Do not promote the preview based on this file alone.
