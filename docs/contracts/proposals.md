# Proposed shared interfaces

**All eight entries are proposals, not accepted APIs or implemented Rust crates.** `planning/contracts.json` intentionally has `state: proposed`, null digests and no provider commits. The `IF-*` owners must turn these outlines into versioned API files, behavior documents, doubles and tests after `BOOT` scaffolding. Freeze only the smallest interface needed by actual consumers.

## config

`CONFIG v1` should distinguish raw configuration, source/metadata, provisioned immutable state and active generation. Agree on JSON omission/null/zero/weak-value behavior, typed errors/status/context, source spans and IDs. Define a transaction request/result for config-path mutations, conditional version/ETag checks and no-op/forced loads. A successful raw edit is not a successful runtime publication. Cancellation, rollback and persistence outcomes must be explicit.

Producer: configuration manager. Consumers: adapters, CLI/admin, module registry and runtime supervisor. Tests: malformed/unknown fields, stale mutation, duplicate IDs, default inference, failure before/after provisioning/start and successful-only persistence.

## module

`MODULE v1` should define typed namespace factories, constructors, provisioning/validation, context lookup, optional/default app construction, shutdown and cleanup. Context owns tasks/cancellation, module ancestry and immutable generation identity. Shared resource leases own their last-user destruction, independently of a single generation. Define partial-provision errors and dependency-cycle handling; do not invent a Go ABI bridge.

Define capability discovery for matcher-provided CEL producer descriptors. A matcher leaf owns its implementation and descriptor; the coordinator owns registry aggregation. Discovery must identify which registered matchers contribute CEL functions without requiring each leaf to edit the CEL engine or a shared dispatch file. Freeze duplicate/unknown capability handling with the HTTP contract.

Producer: core registry/context. Consumers: every app/module. Tests: duplicate/unknown/wrong-kind modules, nested ordering, cached app failures, implicit versus configured app lookup, every failure cleanup path and generation overlap.

## http

`HTTP v1` should cover fallible handler/continuation, typed handler/matcher errors, primary/error/named/subroutes, original and mutable request views, variables/client identity, and lazy placeholders. Pin incoming body ownership, replay/size hints, bounded unread-body cleanup, response predicates/recording, body/trailer completion, flushing and upgrade transfer. HTTP/1, HTTP/2 and HTTP/3 may implement different transport adapters while exposing explicit capabilities.

Freeze the matcher-to-CEL producer contract: function/overload descriptors, macro expansion, argument conversion, constant versus request-time matcher provisioning, typed errors, and capture/placeholder side effects. Matcher providers own their functions, macros and capture behavior; the CEL engine owns environment composition, compilation and evaluation. Producer/consumer tests must include `file()` from file serving, `vars()`/`vars_regexp()` from request context, regex captures, invalid arguments, runtime errors and retry-matcher evaluation. This cross-component contract must precede independent CEL and matcher implementations.

Ownership must survive cancellation and wrapper composition. A flush does not mean a streamed response is complete, and an upload must not be drained before a consuming handler sees it. Tests include static behavior regressions, backpressure, errors after headers, body errors visible in error routes, disconnects, nested wrappers, trailers and stream upgrades.

## storage

`STORAGE v1` should specify key/path semantics, load/store/delete/list/stat, absent keys, permissions, durability/atomic replacement and cross-process locks. Use injected clocks/cancellation and define owner refresh/expiry/recovery. Separate the certificate key/value store from the file-serving filesystem registry, and separate storage interfaces from CLI import/export formats.

Tests require independent processes, failures during writes/renames/lock refresh, cancellation, restart recovery and retained private-key permissions. An in-memory double proves an interface consumer, not durable/cluster-compatible storage.

## proxy

`PROXY v1` should define upstream identity/shared state, selectors, discovery/cache refresh, request-attempt metadata, transport round trips, request copy/header reset, replay policy, response-route outcomes and upgraded stream transfer. Distinguish dial failures, application retries, downstream cancellation, upstream response errors and handler errors after a successful round trip. Error classification must drive health accounting consistently.

Document pool/config lifetime across reloads, DNS and environment-proxy injection, timeout ownership, half-close/trailers and bounded buffering. Tests use deterministic selectors/clocks, controlled origins/DNS, non-replayable uploads, upgrades and real-provider integration; a concrete stock circuit breaker must not be invented from an extension interface.

## tls

`TLS v1` should separate backend handshakes/policies, certificate loaders/resolvers and shared cache, issuers/managers/permission checks, storage, maintenance and challenge planning. Expose the minimum immutable route/hostname view needed for pure auto-HTTPS planning and a later activation stage after listeners start. Client-auth roots/verifiers, session-ticket keys and ECH have distinct capabilities and lifetimes.

Specify a limited static-certificate backend profile for `SEAM-TLS-STATIC`, with real storage/context and ClientHello/ALPN evidence. Keep PKI-derived CA pools, managed certificates, advanced TLS and automatic HTTPS outside that bootstrap claim. Local PKI and certificate-automation clients must be usable before full reverse-proxy transport integration; full managed transport verification later consumes `INT-tls-handshake`. Preserve this staged dependency rather than adding a TLS/HTTP integration cycle.

Pin TLS/QUIC/ACME/backend decisions in ADRs with protocol probes. Tests use temporary certs/roots, fake clocks and local issuers; define failures, renewal/backoff, single-flight issuance, policy precedence, key rotation and cleanup. Rustls alone is not a replacement for CertMagic's management/storage/renewal behavior.

## adapter

`ADAPTER v1` should define source tokens/spans, structural AST/cursor, import/env resolver, warnings and pure adapted JSON output. Separate grammar, imports/snippets, site/listener mapping, directive descriptors/order and runtime provisioning. Matchers/directives can expand into multiple runtime modules. Preserve arrays/order and omission/null semantics in JSON goldens; formatting tests compare bytes.

Tests cover env-before-lex ordering, BOM/quotes/backticks/heredocs, relative imports/globs/args/cycles, default directive order versus `route`, `handle` exclusivity, warning source locations, and all upstream adaptation fixture file types.

## obs

`OBS v1` should define stable log/event/metric/span data and generation-scoped sinks/providers. Request identity includes original/current values, credentials/redaction policy and response completion/write errors. Metrics require bounded cardinality; telemetry providers need reusable/refcounted resources and cleanup. Events propagate synchronously through ancestry and can abort an operation; they are not interchangeable with an async queue.

Tests cover output schemas, filters/writer failure, original request capture, synchronous veto behavior, provider reuse/export cancellation and reload leak detection. Existing Rust JSON logs/counters remain extensions until their scoped Caddy log/metrics behavior is verified.
