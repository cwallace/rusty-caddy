# Migration strategy and research

Research reviewed on **2026-11-29**. This document records the evidence behind the initial design and the gates for extending it. Case studies describe their authors' historical results; they do not predict this project's performance or imply that Caddy needs replacing for security reasons.

## What successful migrations teach us

| Experience | What the source reports | Our decision |
| --- | --- | --- |
| [Discord: Go to Rust, 2020](https://discord.com/blog/why-discord-is-switching-from-go-to-rust) | Discord chose a small, self-contained Read States service after investigating latency spikes. The port was load tested, profiled, and deployed to a single canary before wider rollout; the canary exposed missing edge cases. | Establish a specific workload and behavioral boundary. Preserve functionality first, measure tail latency and memory, then optimize and canary. Discord's old Go/runtime observations are historical, not a benchmark of modern Go or Caddy. |
| [Cloudflare: Pingora, 2022](https://blog.cloudflare.com/how-we-built-pingora-the-proxy-that-connects-cloudflare-to-the-internet/) | Cloudflare replaced an NGINX/Lua origin-proxy layer after evaluating alternatives. Connection sharing and scheduling architecture were major contributors to improved resource use and latency. It also needed to accommodate unusual HTTP behavior seen in practice. | Keep protocol behavior explicit. Design shared connection pools and streaming when proxying arrives. Attribute gains to measured architecture changes, not simply the language. This was a purpose-built replacement, not a mechanically compatible NGINX translation. |
| [Google Android: incremental firmware adoption, 2024](https://security.googleblog.com/2024/09/deploying-rust-in-existing-firmware.html) | Google recommends self-contained components with robust tests, reuse of existing Rust implementations, and prioritizing new or high-risk code. Its C firmware integration uses narrow shims around safe implementations. | Build and verify small capabilities independently. Our boundary will be processes and configuration/HTTP contracts: introducing Go/Rust FFI would add runtime and ownership complexity to this standalone port. That boundary choice is our inference, not Google's guidance for Go. |
| [uutils/coreutils: compatibility tracking](https://github.com/uutils/coreutils#gnu-test-suite-compatibility) | The Rust reimplementation tracks results from the original GNU test suite and publishes a detailed compatibility breakdown. | Treat compatibility as an inventory of tested behaviors with visible gaps. Add upstream-inspired fixtures and differential tests, and avoid claiming a global compatibility percentage from our own small suite. |
| [Cloudflare: Pingora request-smuggling incident, 2025](https://blog.cloudflare.com/resolving-a-request-smuggling-vulnerability-in-pingora/) | A cache-hit path skipped request-body handling before reusing an HTTP/1 connection, enabling request smuggling. Memory safety did not prevent the protocol flaw. | Body consumption, framing, connection reuse, and cache/proxy interactions require explicit adversarial tests. Rust's safety guarantees do not replace protocol security review. |

The common lesson we draw is to preserve observable contracts, choose bounded increments, measure actual workloads, and make deployment reversible. The implementations above used different migration mechanisms; there is no universal translation recipe.

## Why port a Go project?

Go already supplies garbage collection and bounds checks. Ordinary race-free Go code prevents use-after-free. Its memory model nevertheless permits data races that can corrupt multiword values. Safe Rust's ownership and concurrency rules prevent data races, assuming sound unsafe dependencies. Both ecosystems have escape hatches and neither language eliminates protocol or application bugs. See the [Go memory model](https://go.dev/ref/mem), [Rust ownership model](https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html), and [Rust concurrency model](https://doc.rust-lang.org/book/ch16-00-concurrency.html).

Our objectives are stronger compile-time ownership/concurrency guarantees, explicit resource lifetimes, and exploration of memory use and latency without a tracing garbage collector. We have not established a performance or overall security advantage over Caddy. Regressions introduced during a rewrite remain a real engineering concern.

## Initial architecture decisions

### 1. Reimplement behavior in vertical slices

The long-term goal is a Rust implementation of Caddy, including its core HTTP and automatic HTTPS capabilities. Start with a running JSON-to-HTTP slice and grow the supported surface feature by feature. Retain the Go binary as an external reference. Avoid translating goroutines, interfaces, and packages one-for-one; use Rust ownership, enums, traits, and async tasks where they fit the verified contract.

Pin the upstream tag, source commit, and oracle binary checksums. An upstream update is a reviewed change: run the existing corpus against old and new Caddy versions, identify differences, then update the pin and documentation deliberately.

### 2. Preserve Caddy's lifecycle boundaries

[Caddy separates its command, configuration core, and modules](https://caddyserver.com/docs/architecture). Mirror those responsibilities with a small workspace. The preview parses and validates its supported configuration, binds all listeners, then starts accepting requests; startup failure drops acquired resources. The full lifecycle must characterize provision/start/publication and admin/resource side effects separately. Failed raw-configuration rollback must not be treated as proof that every side effect was undone.

The preview uses a closed handler enum. The implementation program makes a typed module registry, generation/resource ownership, and fallible middleware contracts early prerequisites for parallel feature work. Existing Go plugins cannot run in a Rust process; compatibility here will require rewritten modules, not Go binary compatibility.

### 3. Reuse established protocol implementations

Use Tokio for asynchronous I/O and Axum/Hyper for HTTP/1 transport. Keep our code focused on Caddy behavior. This is our current stack choice, based on the [Axum/Tower integration](https://docs.rs/axum/latest/axum/), not a conclusion that Pingora is unsuitable. Before proxying, compare the relevant Hyper/Tower and Pingora building blocks against Caddy's streaming, pooling, TLS, and portability requirements.

Do not implement a new HTTP parser or cryptography. Evaluate rustls and ACME libraries against certificate storage, renewal, issuance policy, and interoperability tests before adding HTTPS. Preserve backpressure; any buffering or task spawning must have an explicit bound.

### 4. Reject behavior we cannot enforce

Unknown JSON fields/modules are errors. The initial configuration must explicitly disable the admin API and automatic HTTPS. In particular, never silently discard authentication, TLS, trusted-proxy, or routing options. The accepted subset and intentional differences live in [compatibility.md](compatibility.md).

### 5. Make the safety boundary auditable

Every workspace crate inherits `unsafe_code = "forbid"`. This applies to our source only. Minimize dependency features, commit `Cargo.lock`, pin the toolchain and CI actions, run RustSec auditing, and review dependency changes. [OpenSSF explains why dependency and FFI boundaries remain relevant](https://memorysafety.openssf.org/memory-safety-continuum/); [RustSec](https://rustsec.org/) provides advisory checks. The absence of advisories is not proof of soundness.

## Evidence required for each increment

1. **Contract:** identify the pinned upstream module, config fields, defaults, errors, and intentional exclusions. Read the implementation as well as the documentation.
2. **Examples:** capture successful and failing configurations plus representative request/response pairs. Reuse upstream tests where practical, retaining attribution and reviewing licensing before copying source or fixtures.
3. **Implementation:** validate before serving, keep request state immutable where possible, return contextual errors, and document resource ownership/cancellation.
4. **Validation:** add focused Rust tests and compare the supported behavior with the pinned Go executable. Test shutdown, cancellation, startup rollback, and error paths appropriate to the change.
5. **Hardening:** before accepting untrusted traffic for that feature, add fuzz/property tests and malformed-input, resource-limit, and protocol-security cases. A passing happy-path differential suite is insufficient.
6. **Measurement:** use release binaries, the same config and load generator, and fixed hardware. Record toolchains, source revisions, OS, CPU, concurrency, payloads, warmup, repetitions, throughput, error rate, p50/p95/p99/p99.9 latency, CPU, and RSS. Test sustained load and slow clients; use a load generator that avoids coordinated omission. Agree on acceptable regressions before judging results. The [initial low-load baseline](../benchmarks/README.md) is a smoke observation; realistic capacity, sustained-load and tail-latency qualification remain open.
7. **Rollout:** only after operational gates pass, replay sanitized traffic in isolation, then use an explicitly authorized canary with error/latency/resource thresholds and an immediate route back to the known Go deployment. Do not shadow writes or certificate issuance. No production rollout is part of the initial setup.

A feature is complete only when its contract, fixtures, implementation, and documented limitations agree. File count and translated lines are not completion criteria.

The [implementation program](plan/README.md) turns these migration principles into subsystem dossiers, interface contracts, exclusive agent packets, and component/composition gates. Its inventories distinguish stock module coverage, non-module facilities, and external behavior dependencies. Proposed APIs and documentation do not claim implemented behavior.

## Current evidence and limits

The differential corpus covers literal responses, path/host/method routing, normalization and escaping, headers, bodyless statuses, and HEAD behavior. A separate socket suite checks configured limits, malformed requests, body draining and reuse, Expect handling, and stalled clients. Property tests cover matcher invariants and arbitrary config/pattern input. These checks do not run Caddy's full upstream suite, demonstrate full protocol conformance, establish performance parity, or authorize production replacement.

The routing/resource milestone adds a shared connection cap, header/read/write/idle deadlines, optional JSON access logs, numeric runtime counters, and a bounded open-loop baseline runner. Benchmarks are low-load smoke observations rather than capacity or tail-latency guarantees. The preview still lacks reload, proxying, TLS, full Caddy logging/metrics compatibility, and production qualification. Keep the example on loopback while developing.
