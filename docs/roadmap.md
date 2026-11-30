# Roadmap

The goal is a Rust implementation of Caddy. This sequence keeps each increment independently runnable and testable; it is not a promise of dates or complete ecosystem compatibility.

The [implementation program](plan/README.md) now supplies the detailed subsystem map, dependency graph, agent packets, and verification gates. The numbered milestones below remain capability checkpoints. Shared module/configuration/reload, middleware/body ownership, and interface foundations must begin before the proxy and TLS milestones; they are prerequisites rather than work postponed until milestone 4. Pure adapter work and independent component specifications can proceed concurrently.

## 0. Foundation

- [x] Apache-2.0 license, upstream attribution, and pinned source reference.
- [x] Research-backed migration decisions and explicit compatibility contract.
- [x] Rust workspace, locked dependencies, pinned stable toolchain, unsafe-code prohibition.
- [x] Strict JSON validation, method routes, literal responses, multiple HTTP/1 listeners.
- [x] Graceful shutdown, bounded drain, and listener startup rollback.
- [x] Rust tests and a reproducible differential harness against Caddy.
- [x] CI definitions for formatting, Clippy, documentation, platform tests, differential checks, and dependency auditing.

Exit: example serves successfully, all required checks pass, and unsupported settings fail clearly. This milestone is a development preview.

## 1. Routing and resource boundaries

- [x] Inventory upstream matcher semantics: exact/glob/escaped paths, hosts, methods, and matcher-set composition.
- [x] Add matchers one at a time with differential cases for normalization, percent encoding, case, and ordering.
- [x] Add configurable connection limits, header size/read deadlines, idle timeouts, and bounded request handling.
- [x] Add structured access logs and basic operational metrics.
- [x] Add config/matcher property and fuzz-smoke tests, framing/keepalive adversarial tests, cancellation tests, and load baselines.

Exit: documented supported routing agrees with upstream fixtures; limits and malformed traffic are tested; measurements are reproducible.

Implemented scope and exclusions are in [routing-resource-limits.md](routing-resource-limits.md). Verification now includes 112 HTTP fixture requests, 29 raw socket scenarios against the pinned Caddy binary, and 29 Rust tests (including four 512-case property tests). The checked-in baseline is a low-load smoke observation, not performance qualification. IDNA host configuration and bracket/backslash path globs remain explicitly unsupported.

## 2. Reverse proxy

- [ ] Record a stack decision comparing Hyper/Tower and Pingora against our actual requirements.
- [ ] Streaming uploads/downloads, shared connection pools, timeouts, cancellation, and backpressure.
- [ ] Header forwarding, hop-by-hop filtering, forwarding trust rules, and upstream Host semantics.
- [ ] Explicit retry policy, including protection against replaying non-idempotent requests.
- [ ] Request-smuggling, unread-body, connection-reuse, disconnect, and upstream-failure regressions.
- [ ] Expand oracle tests to an isolated upstream server; benchmark realistic payload/concurrency distributions.

Exit: the supported proxy contract is verified end to end, memory stays bounded under slow peers, and failures do not contaminate reused connections.

## 3. TLS and automatic HTTPS

- [ ] Evaluate rustls and maintained ACME clients; document crypto and unsafe dependency boundaries.
- [ ] Static certificates, SNI/ALPN, HTTP/2, secure defaults, and handshake limits.
- [ ] Certificate persistence, issuance policy, ACME staging, renewal, rate limiting, and concurrent storage access.
- [ ] Test expiration, renewal failure, restarts, storage failure, and fallback behavior without issuing production certificates.

Exit: automated staging/interoperability coverage and operational recovery plans pass; no production certificate side effects are required for tests.

## 4. Configuration lifecycle and ecosystem

- [ ] Characterized reload: provision/start/publish candidate generations, preserve serving behavior on failure, drain old requests, and account for local/remote admin and resource side effects.
- [ ] Secure admin API with origin/host/access policy and persistence semantics.
- [ ] Caddyfile lexer/parser/adapter fixtures, then named handler registry and extension APIs.
- [ ] Static files, headers, redirects, rewrites, encoding, logging/metrics integrations.
- [ ] HTTP/3, advanced transports, and remaining standard modules after their prerequisites.

Exit: feature-specific upstream parity is demonstrated; plugin/source compatibility and intentional differences remain documented.

## 5. Production qualification

- [ ] Independent protocol/security review, fuzz corpus, extended soak/load runs, and dependency/license review.
- [ ] Continuous coverage-guided fuzzing and native Windows Caddy oracle coverage.
- [ ] Complete operational docs, build/release provenance, upgrades, and rollback procedures.
- [ ] Authorized sanitized replay, canary thresholds, and rollback drills against the Go deployment.

Exit: explicitly defined workloads and configurations meet agreed correctness, availability, and resource targets. A production replacement claim requires evidence beyond passing this repository's initial fixtures.
