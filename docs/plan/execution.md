# Execution phases and dependency gates

The source of task IDs, dependencies, ownership, and status is `planning/work-packages.json`. Phase labels describe integration goals, not a demand to finish every earlier subsystem before any later research begins. The current roadmap milestones remain historical capability checkpoints; this program supplies their actual dependency ordering.

## Phase 0 — preserve and characterize

Keep the existing preview and its exact supported subset green. Run the `SPEC-<component>` packages concurrently. Each produces a complete field/default/error/lifecycle specification, source/test index, acceptance matrix, and isolated oracle corpus. The filled architecture dossiers are the starting map, not substitutes for field-level specifications.

The corpus is staged under `tests/upstream-corpus/<component>/`; it is inert. Today's compatibility loader activates every JSON file in `tests/compatibility/`, so agents must not put future unsupported cases there. Inventory upstream stock modules and non-module surfaces separately. Pin external-library versions and inspect relevant external source/contracts before choosing Rust replacements.

## Phase 1 — make parallel implementation possible

`BOOT` owns the shared workspace/registry/CI decisions and scaffolding. It should create the smallest useful API/build harness, not a new crate per Caddy module. Proposed ownership roots are directory reservations until the scaffolding ADR is accepted; changing those roots requires updating the affected packets centrally.

Eight `IF-*` packages freeze contracts and executable producer/consumer doubles:

| Contract | Establishes | Gates |
| --- | --- | --- |
| `CONFIG` | Raw tree versus generation state, typed errors, source positions, strict decoding | All configuration consumers |
| `MODULE` | Typed factories/namespaces, context/app lookup, cleanup and shared leases | Independent apps/modules and reload-aware resources |
| `HTTP` | Fallible middleware, request context, body/response/trailer/upgrade ownership | HTTP handlers, proxy, files, encoding, templates |
| `STORAGE` | Key/value/stat/list/delete, atomic writes, locks, clocks and cancellation | Persistence, PKI and certificate automation |
| `PROXY` | Transport, attempts, upstream state, replay and stream transfer | Transport/policies/discovery/retries/FastCGI |
| `TLS` | Resolver/loaders, policy/client auth, issuer/manager/challenge boundaries | Static TLS, PKI, automation and auto-HTTPS |
| `ADAPTER` | Tokens/spans/warnings, AST/cursor, pure adapter output, directive descriptors | Parallel lexer/parser/import/formatter/compiler work |
| `OBS` | Log/event/metric/span data and generation-scoped providers | Shared observability and abort-capable events |

Acceptance freezes an API/document **content digest**, version, provider commit, compatibility notes, and tests. Naming a trait or merging an empty crate does not freeze its semantics. Backend choices (Hyper/Tower versus Pingora, TLS/QUIC, ACME, CEL, Go-template compatibility) get explicit ADRs and short interoperability probes. Existing Tokio/Hyper serving is the baseline, not permission for agents to independently replace the transport.

Two current assumptions must be removed with regressions preserved before general handlers integrate:

1. `ConnectionApp` currently drains uploads before dispatch and supplies an empty body. Move unread-body draining to a post-handler policy; real consumers must own/stream the incoming upload.
2. The current I/O state treats the static response's flush as completion. Streaming needs a distinct lifecycle for headers, interim flushes, body, trailers, and upgrades. A wrapper must preserve capabilities and transfer ownership explicitly.

The registry must also replace the closed `RawHandler` enum and single-app raw configuration seam. The coordinator aggregates per-module descriptors and namespace/type checks. Feature agents own leaf implementations and descriptors, not central dispatch tables or `Cargo.lock`.

## Phase 2 — independent component lanes

Once a packet's own specifications and required contracts are verified, its implementation can begin against approved doubles. Do not wait for unrelated interfaces or all provider implementations.

- **Core/control lane:** config tree, registry/context, generation supervisor, listener reuse, file storage/locks, then local admin and persistence/resume.
- **HTTP lane:** fallible pipeline, request identity, body/response lifecycle; then independent matcher families, headers/rewrite, request body/timeouts, files, encoding, auth, templates and interception.
- **Proxy lane:** request policy, outbound HTTP/TLS/pools, network proxy, upstream state, policy families, DNS discovery, health, retry/replay, response routes, streaming/upgrades and FastCGI.
- **TLS lane:** static loaders/policies/client auth first; shared cache and storage; local PKI; certificate automation/ACME/managers; then phased auto-HTTPS. Session tickets/ECH are separate leaves.
- **Configuration lane:** lexer, parser/cursor, env/import graph, formatter, site mapping, directive order and directive parsers. This lane can produce valid JSON for runtime features that are still unsupported, while reporting that distinction.
- **Operations lane:** logging/filter/writer compatibility, metrics/OTLP, synchronous events, tracing lifecycle, CLI/platform and release/extension policy.
- **Evidence lane:** feature activation manifests, fixtures for origins/DNS/CA/clocks, upstream corpus ingestion, native-platform oracles, fuzzing/soak and load tooling.

An implementation packet is not a promise to port every file under an upstream Go package. The packet's input/output, exclusive write paths and acceptance cases define its boundary. Split unusually broad language/protocol packets during specification rather than running multiple agents against the same unfinished file.

## Phase 3 — real-provider component integration

`INT-<component>` packages consume candidate implementation commits and verified upstream-provider integrations. An integration package may start merging candidate leaves once they are `implemented`, but cannot claim parity until real providers are wired and independent evidence passes. This is why `build_dependencies` and `integration_dependencies` are different fields.

Important dependency shapes, with the static TLS bootstrap separated from full TLS verification:

```mermaid
flowchart TD
  Interfaces[Accepted interfaces and producer/consumer doubles] --> Core[Registry, context, shared leases]
  Interfaces --> Store[Storage and locks]
  Core --> Context[Request context]
  Core --> Listen[Listener reuse]
  Core --> StaticTLS[SEAM-TLS-STATIC: static loaders and policies]
  Store --> StaticTLS
  StaticTLS --> Listen
  Context --> HTTP[Fallible HTTP and streaming lifecycle]
  Listen --> HTTP
  StaticTLS --> PKI[Local PKI and ACME server]
  HTTP --> PKI
  PKI --> Automation[Certificate cache and issuance]
  HTTP --> Events[Events and tracing]
  Events --> Automation
  StaticTLS --> Automation
  Store --> Automation
  PKI --> FullTLS[INT-tls-handshake: full TLS integration]
  Automation --> FullTLS
  HTTP --> Client[INT-proxy-transports: outbound HTTP, managed TLS and streams]
  StaticTLS --> Client
  FullTLS --> Client
  Client --> Proxy[Proxy orchestration]
  Core --> Upstreams[Selection, discovery, health state]
  Upstreams --> Proxy
  Automation --> AutoHTTPS[Phased automatic HTTPS]
  HTTP --> AutoHTTPS
  HTTP --> Matchers[HTTP matchers]
  Matchers --> AutoHTTPS
  FullTLS --> AutoHTTPS
  Context --> Adapter[Pure Caddyfile compiler]
  HTTP --> Admin[Local admin]
  Adapter --> Admin
  Core --> Admin
  Automation --> Remote[Remote identity and loaders]
  Admin --> Remote
  Client --> Remote
```

`SEAM-TLS-STATIC` consumes candidate static loaders/policies with verified storage and module context. Its independent TLS-client evidence covers static certificates, ClientHello and ALPN, excluding PKI-derived CA pools, managed issuance, automatic HTTPS and advanced TLS. That verified backend unblocks listener/HTTP/local-PKI integration while full TLS work continues.

The integration chain is `SEAM-TLS-STATIC` → listeners/HTTP → local PKI/ACME → certificate automation → `INT-tls-handshake` → `INT-proxy-transports`. The transport integration explicitly requires both the static seam and full TLS integration before claiming managed-certificate or CA-pool behavior. Consumer leaves can still be implemented earlier against approved contracts and doubles.

This graph is an integration schedule, not a Go import graph. Local PKI and certificate automation use their scoped TLS/backend clients during bootstrap; they do not require the fully integrated reverse-proxy transport. Full TLS therefore never becomes an early prerequisite of HTTP. Automatic HTTPS runs after HTTP/matchers, full TLS and automation, avoiding a TLS/HTTP cycle. Embedded local ACME and outbound/public ACME remain separate components.

Reload/control foundations are early work, not cleanup after all plugins. A generation has candidate provisioning, start, remote setup, publication and old-generation cleanup stages. Local admin replacement occurs during provisioning; identity/remote admin/loader setup occurs before publication. Record failures at each stage rather than assuming raw JSON rollback undoes all side effects.

## Phase 4 — cross-component qualification

The six `GATE-*` packages validate composed HTTP, proxy/FastCGI, automatic HTTPS/local PKI, control/reload, configuration adaptation, and the release profile. Cover ordering interactions such as rewrite → auth → proxy, templates → encode, file Range → precompressed representation, response interception, errors after upstream success, certificate rotation under traffic, and failed reload during active upgrades.

- `GATE-HTTP` includes verified `INT-templates` alongside routing, matchers, transformations, files, compression and authentication, so template/encoding composition cannot qualify ahead of its providers.
- `GATE-PROXY` includes verified `INT-http-matchers` alongside proxy, FastCGI and transformations, covering real CEL/request matcher bindings used by retry policy.
- `GATE-CONTROL` includes verified `INT-proxy-upstreams` and `INT-logging-metrics` alongside admin, remote configuration and CLI, covering the proxy admin extension and logging behavior through real control endpoints and generation changes.

The release gate consumes all 28 component integrations and the five scenario gates. It also requires independent review, extended fuzz/soak/load runs, supported-platform evidence, artifact/license/provenance checks, operational recovery and rollback drills. Actual deployment, public certificate issuance, or trust-store changes are not tasks executed by this planning request.

## Scheduling without false precision

There is no reliable calendar estimate before specifications expose the language, protocol, and external-library gaps. Size packets by one bounded behavior slice/review, not translated lines. Keep a backlog of ready documentation, corpus and pure-algorithm work so agents can make progress while integration changes serialize. Limit builds, memory-heavy fuzzers, ports and CI activity to available capacity; the number of safe independent packets is not the number of simultaneous compilation jobs.
