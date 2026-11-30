# Rusty Caddy

An experimental, incremental Rust reimplementation of [Caddy](https://github.com/caddyserver/caddy). The goal is to preserve Caddy's useful behavior while expressing its configuration lifecycle and HTTP services in idiomatic Rust.

**Development preview.** This is a working HTTP-only foundation, not yet a replacement for Caddy. Automatic HTTPS, reverse proxying, file serving, Caddyfiles, and the administration API are not implemented. Unsupported configuration is rejected.

Independent project; not affiliated with or endorsed by Caddy.

## Run it

Install [Rust through rustup](https://rust-lang.org/tools/install/). The checked-in toolchain file selects Rust 1.100.1.

```sh
cargo run --locked -- validate --config examples/hello.json
cargo run --locked -- run --config examples/hello.json
```

Then, from another terminal:

```sh
curl -i http://127.0.0.1:8080/
```

The example listens only on loopback. Ctrl-C or SIGTERM on Unix stops the listeners and drains connections with a ten-second deadline.

This initial checkout also has an ignored local toolchain in `.tools`. On macOS/Linux, `./scripts/cargo.sh` selects that toolchain when present, or uses your normal Cargo installation:

```sh
./scripts/cargo.sh run --locked -- run --config examples/hello.json
```

## What works

- A strict subset of Caddy JSON configuration, provisioned before any listeners start.
- Multiple HTTP/1 TCP listeners and servers with atomic listener startup.
- Ordered routes with method, exact/wildcard host, and normalized/escaped path matcher sets.
- Literal `static_response` bodies, statuses, and repeated response headers.
- HEAD responses and suppression of bodies for 204/304 responses.
- `run`, `validate`, `--help`, and `--version` commands.
- Caddy-compatible header budgets and header/read/write/idle deadlines.
- Shared connection admission cap, owned connection tasks, access logs, and runtime counters.

See the [exact compatibility contract](docs/compatibility.md), [migration research and decisions](docs/migration-strategy.md), and [roadmap](docs/roadmap.md).

The [Caddy-to-Rust implementation program](docs/plan/README.md) maps the pinned upstream into 28 subsystems and 170 work packages. Start there for architecture dossiers, shared interface proposals, parallel agent ownership, and behavior-verification gates. [AGENTS.md](AGENTS.md) is the repository entry point for workers; [planning](planning/README.md) documents the dependency-aware queue.

For routing patterns, timeout settings, and the Rust-specific connection cap, see [routing and resource limits](docs/routing-resource-limits.md). For example:

```sh
RUST_LOG=info ./scripts/cargo.sh run --locked -- run --config examples/routing.json --max-connections 128 --access-log --log-json
```

## Development checks

```sh
python3 scripts/plan.py check
python3 -m unittest discover -s tests/planning -v
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo doc --workspace --no-deps --locked
cargo install cargo-audit --version 0.23.0 --locked
cargo audit
```

Use release binaries for performance measurements. This project makes no performance claims yet.

## Test against Caddy

The reference is pinned in [upstream.json](upstream.json): Caddy v2.11.9 at commit `0d98caea58f794f88e709b1bef2880996a471bca`.

```sh
cargo build --locked
python3 scripts/fetch-caddy.py
python3 scripts/compatibility.py --caddy .tools/caddy-v2.11.9
python3 scripts/protocol.py --caddy .tools/caddy-v2.11.9
python3 scripts/observability.py
```

The download helper verifies a checked-in SHA-512 digest and supports macOS arm64 and Linux amd64. On other platforms, supply your own v2.11.9 binary. The Python 3 harness starts isolated loopback processes, compares HTTP results, checks graceful termination, and cleans them up. It does not send traffic to an existing Caddy instance.

These fixtures demonstrate a small supported subset. They are not a measurement of total Caddy compatibility.

Property tests exercise matcher invariants and arbitrary config/pattern inputs. The socket suite checks malformed requests, parser budgets, uploads, connection reuse, and deadline behavior. A reproducible, bounded load generator and initial observations are in [benchmarks](benchmarks/README.md).

## Structure

| Crate | Responsibility |
| --- | --- |
| `rusty-caddy-core` | Parse, validate, and provision immutable configuration |
| `rusty-caddy-http` | Match routes, serve HTTP, manage listener lifetimes |
| `rusty-caddy` | CLI, configuration files, signals, startup logging |

Workspace crates forbid `unsafe` code. Dependencies may contain unsafe code; the lint does not establish safety of the whole dependency tree.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE) for upstream attribution.
