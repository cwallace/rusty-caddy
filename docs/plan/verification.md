# Behavior specifications and compatibility evidence

## Every component's specification

The initial architecture chapters explain the system. A `SPEC-*` package turns its subsystem into a field-level contract before implementation:

1. Pinned source files, symbols, module/command/adapter IDs, upstream tests and external dependencies.
2. Inputs/outputs: config fields, required/optional/default values, omitted/null/zero/negative behavior, placeholder and environment timing, serialization and warning/error outcomes.
3. State transitions: construction, provision, validate, start, use, cancellation, stop, cleanup, reload overlap and persistence/restart.
4. Resource ownership: sockets/tasks/bodies/buffers/files/locks/caches/keys/exporters; bounds/backpressure; last-user destruction; who may perform an external effect.
5. Valid, invalid, boundary, adversarial, platform and cross-feature cases with observable expected behavior and justified intentional differences.
6. Rust contract/ownership plan, language/backend ADRs, actual test commands, independent review and a task split small enough for one agent/change.

Use the [behavior template](../../planning/templates/behavior-spec.md). A source filename list without defaults/lifetime/error behavior is not a completed specification.

## Types of evidence

| Layer | What to compare or prove | What it does not prove |
| --- | --- | --- |
| Static inventory | Stock module ID, source location/digest, owning packet and external requirements | A working or enabled Rust module |
| Config/adapter goldens | Acceptance/rejection, semantic JSON, field presence/null, array order, warning spans; formatter bytes separately | Runtime support for adapted JSON |
| Unit/property/doubles | Algorithm behavior, type contracts, failure/cancellation and resource invariants | Real-provider integration or complete Caddy parity |
| Differential HTTP/socket | Status/body/selected headers, errors, framing/reuse/deadlines and protocol behavior in a declared case profile | Unexercised configurations, languages or platforms |
| TLS/ACME/DNS/FastCGI | Independent clients/origins and disposable authorities with pinned protocol vectors | Production CA, public DNS or system trust effects |
| Lifecycle/storage | Same-port reload, failed candidate, old traffic survival, cleanup, restart and independent-process locking | All side effects rolling back atomically |
| Composed integration | Real providers at one integrated head and order/failure matrix | A release or production readiness by itself |
| Qualification | Fuzz/soak/load/resource and supported-platform/release evidence | Universal security or language-wide performance claims |

## Oracle profile and corpus activation

The current oracle is the checksum-verified Caddy v2.11.9 release. `planning/upstream-modules.json` records the stock binary's module set and provenance; `planning/upstream-dependencies.json` records pinned `go.mod` requirements, not a resolved runtime SBOM. Caddy's Go directive is not the release binary's compiler version. A custom-provider oracle must record its exact build/module/dependency profile separately.

Before activation, discoveries live in `tests/upstream-corpus/<component>/<packet>/` with source/test attribution and captured inputs/results. They must not enter today's flat `tests/compatibility/*.json` scan. `IMPL-conformance-infra-features` introduces explicit per-feature/case activation, canonical comparison rules, oracle identity and unsupported-gap reporting. Verifiers run candidate profiles before promotion; only verified cases enter advertised support profiles. Expected gaps are visible and specific, never a blanket skip.

Each case record should name case ID, owning feature/packet, upstream source/test revision, config/input, environment/platform, command/client, expected observation, volatile fields excluded and why, fixture dependencies, and artifacts/digests. Use structural JSON comparison for adapter outputs while preserving ordered arrays/omission/null; compare exact bytes for formatter/output cases where bytes are the contract. Request/status-only tests do not stand in for framing, timeout-response, body, warning or cleanup evidence.

The adapter importer must ingest all **270 non-directory files** in the pinned `caddytest/integration/caddyfile_adapt/`, including `.txt`, using the upstream delimiter/expected-JSON-or-error semantics. Preserve source attribution and platform/newline handling; warnings need asserted cases of their own.

## Required negative and composition cases

- **Core/admin:** unknown and wrong-kind modules, duplicate IDs, stale ETag, array mutations, no-op/forced config, failure during provision/start/identity/remote setup, local admin replacement, listener lease cleanup and successful-only persistence.
- **HTTP:** invalid Host/URI/header framing, unread uploads/Expect, partial reads/writes, errors before and after headers, groups/terminal/named/error routes, wrapper capability preservation, trailers/upgrades and per-protocol resource limits.
- **Proxy:** non-replayable writes, dial failure versus upstream response error, per-attempt header reset, stale discovery, client cancellation/499, health expiry, poisoning of reused connections, half-close and old upgraded streams during reload.
- **Files/templates/encoding/auth:** traversal/canonicalization/platform aliases, originals versus rewrites, Range/ETag/precompressed interactions, Go-template/CEL/URLPattern language gaps, recursive subrequests, CPU/memory cost and credential/log treatment.
- **TLS/storage/PKI:** invalid cert/key, policy precedence, mTLS roots, on-demand denial before issuance, competing issuance/locks, renewal/revocation/OCSP/backoff, disk-full/crash/restart, CA/database failure, key/ticket/ECH rotation and cleanup.
- **Observability/platform:** schema and redaction, bounded metric labels, synchronous event veto, refcounted exporters, signals/Windows services/Unix sockets and stdout/stderr/exit outcomes.

## Promotion and release reports

An implementation handoff records what actually ran and what still uses doubles. Component integration replaces doubles with real providers. A verifier must identify the integrated commit, matching CI commit/run, independent reviewer/verifier, feature profile, case set and artifact hashes. Contract content changes invalidate dependent bindings; a green result at an earlier worker head cannot verify a newer merged tree.

The query validator checks structural DAG/ownership/hash/evidence consistency. It does not contact GitHub to prove that a supplied CI URL passed, inspect the correctness of assertions, or acquire claims. The independent verifier must inspect actual CI/artifacts and the integrated source. Never mark a task or module verified solely to unblock dependents.

Final qualification uses longer coverage-guided fuzzing, native supported-platform oracles, protocol/security review, open-loop load/soak, resource-leak and recovery testing, and build/license/provenance checks. The existing 6,000-request low-load baseline is a reproducible smoke observation; it is not a capacity test or production gate.
