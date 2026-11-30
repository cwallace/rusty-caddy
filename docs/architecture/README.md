# Caddy architecture and Rust implementation map

This map describes pinned Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`, and the proposed decomposition of its Rust reimplementation. The Rust baseline is `72affeba3c10eec3e6dfef9ac577e541ea6762bb`. These documents and work packages add planning, not runtime capabilities.

The existing preview accepts a strict JSON subset, serves literal HTTP/1 responses, matches path/host/method routes, and enforces the documented connection/header/time limits. It also has basic CLI and Rust-specific observability facilities. Reload, general middleware, file serving, reverse proxying, TLS, automatic HTTPS, Caddyfiles and administration remain future work. The [compatibility contract](../compatibility.md) defines the exact supported behavior.

## Reading and source boundaries

Start with the subsystem that owns the behavior, then follow its dependencies:

- [Core and security](core-and-security.md): configuration generations, modules, listeners, storage, TLS, certificate automation, PKI and control APIs.
- [HTTP and proxy](http-and-proxy.md): request state, routing and middleware, files, representations, templates, authentication and upstream I/O.
- [Configuration and operations](config-and-operations.md): Caddyfile compilation, commands/platforms, logs/metrics/events/traces, evidence and distribution.
- [External boundaries](external-boundaries.md): behavior delegated to Go and external dependencies; required replacement decisions and probes.
- [Execution plan](../plan/execution.md), [agent protocol](../plan/agents.md), [verification requirements](../plan/verification.md) and [proposed contracts](../contracts/proposals.md): how agents turn this map into bounded, reviewed work.

The machine-readable [component index](../../planning/components.json), [stock module inventory](../../planning/upstream-modules.json), [dependency inventory](../../planning/upstream-dependencies.json) and [work packages](../../planning/work-packages.json) retain exact source/ownership and dependency metadata. Proposed Rust directories are ownership reservations; they do not assert that a crate or API exists. All eight shared interface contracts initially remain proposals.

The stock oracle reports **136 IDs**, including the Caddyfile adapter in its separate registry. The inventory records each ID's source location/digest and owner. The source-only `tls.client_auth.verifier.dummy` is recorded separately. Counts identify the reference build; registration counts cannot measure compatibility. Configuration transactions, process control, language semantics and external-library behavior also matter even when they have no module ID. [Standard imports][standard] and [HTTP imports][http-standard] explain the upstream build composition.

## The 28 components

Each link opens a filled dossier with source symbols, flow, inputs/outputs, lifecycle, failure/resource cases, proposed seams and parallel implementation opportunities. “None” means the Caddy subsystem is unimplemented; a narrowly related transport primitive or Rust dependency is not its implementation. Every partial entry is limited to the baseline contract.

| Component | Responsibility | Current Rust coverage |
| --- | --- | --- |
| [core-config](core-and-security.md#core-config) | Raw JSON, IDs/path transactions, generations, persistence | Startup-only strict subset |
| [module-lifecycle](core-and-security.md#module-lifecycle) | Typed registries, app lookup, provisioning/validation/cleanup | None; closed enums today |
| [listeners](core-and-security.md#listeners) | Addresses, shared leases, wrappers and protocol entry | Bounded TCP/HTTP/1 startup |
| [storage](core-and-security.md#storage) | Durable keys/metadata and cross-process coordination | None |
| [tls-handshake](core-and-security.md#tls-handshake) | Selection, trust/client auth, ALPN, tickets and ECH | None |
| [certificate-automation](core-and-security.md#certificate-automation) | Cache, issuers/managers, renewal and maintenance | None |
| [automatic-https](core-and-security.md#automatic-https) | Infer policies, redirects/listeners and activate management | None; must be disabled |
| [pki-acme-server](core-and-security.md#pki-acme-server) | Local CAs, trust maintenance and embedded ACME | None |
| [admin-api](core-and-security.md#admin-api) | Local control, config mutations and extension endpoints | None; must be disabled |
| [remote-config](core-and-security.md#remote-config) | Managed identity, remote authorization and config pulls | None |
| [request-context](http-and-proxy.md#request-context) | Original/current request, variables and lazy placeholders | Transport metadata only; context model absent |
| [http-engine](http-and-proxy.md#http-engine) | Fallible middleware, routes, errors, body/response lifecycle | Static HTTP/1 dispatch subset |
| [http-matchers](http-and-proxy.md#http-matchers) | Matcher sets, captures, identity, CEL and URLPattern | Path/host/method subset |
| [http-transforms](http-and-proxy.md#http-transforms) | Responses, headers, rewrites, request bodies and timeouts | Literal responses only |
| [file-serving](http-and-proxy.md#file-serving) | Filesystem registry, file matching, serving and browsing | None |
| [compression](http-and-proxy.md#compression) | Dynamic encoders and precompressed representations | None |
| [templates](http-and-proxy.md#templates) | Go templates/functions and virtual subrequests | None |
| [authentication](http-and-proxy.md#authentication) | Providers, credentials and password-hash verification | None |
| [proxy-core](http-and-proxy.md#proxy-core) | Attempt/retry orchestration and response routes | None |
| [proxy-transports](http-and-proxy.md#proxy-transports) | Outbound HTTP/TLS, pools, network proxies and streams | None |
| [proxy-upstreams](http-and-proxy.md#proxy-upstreams) | Selection/discovery, shared host state and health | None |
| [fastcgi](http-and-proxy.md#fastcgi) | FastCGI records, environment and PHP path mapping | None |
| [caddyfile](config-and-operations.md#caddyfile) | Lexer/imports/compiler, directives and adapters | None |
| [cli-platform](config-and-operations.md#cli-platform) | Inputs, commands, signals, process/services and environment | Basic foreground CLI/Unix shutdown |
| [logging-metrics](config-and-operations.md#logging-metrics) | Log pipelines, metrics and exporters | Rust events/counters; Caddy formats absent |
| [events-tracing](config-and-operations.md#events-tracing) | Synchronous operation events and distributed tracing | None |
| [conformance-infra](config-and-operations.md#conformance-infra) | Oracles, activation, fixtures, fuzzing and load evidence | Scoped HTTP/socket/property tooling |
| [release-extensions](config-and-operations.md#release-extensions) | Build profiles, extensions, packages and provenance | Workspace/CI/attribution foundation |

## Configuration and generation flow

Upstream [configuration core][core] preserves both the raw editable representation and a provisioned runtime context. An adapter first emits JSON; successful adaptation alone establishes no runtime support. Conditional mutations, `@id` addressing, strict decoding, no-op detection and forced reload have separate observable outcomes.

```mermaid
flowchart TD
    Input[JSON or adapter output] --> Edit[Serialized raw-tree mutation and strict decode]
    Edit --> Provision[Candidate context: logs, storage, local admin, apps]
    Provision --> Start[Start candidate apps and their listeners/tasks]
    Start --> Finish[finishSettingUp: identity, remote admin, config loaders]
    Finish --> Publish[Publish currentCtx]
    Publish --> Retire[Stop and clean old generation]
    Retire --> Save[Optional autosave of successful config]
    Provision -. failure .-> Reject[Reject candidate; restore raw tree; perform applicable cleanup]
    Start -. failure .-> Reject
    Finish -. failure .-> Reject
```

This is the inspected ordering, not a claim of universal transactional rollback. Local admin replacement happens during provisioning. Candidate apps can already have started when identity/remote setup fails. [caddy.go:363–400][publish] calls `run`, publishes only after it returns successfully, then retires the old context and autosaves; [run and provisioning][run] start apps and call `finishSettingUp` before returning. A failed raw-tree transaction does not by itself prove that every admin listener or external side effect was restored. Test each failure stage with old traffic and resources still in flight.

Contexts own cancellation and cleanup; shared listener/cache/writer resources need leases whose final user controls destruction. `App` may instantiate a default app, while `AppIfConfigured` reports absence. Events can synchronously affect the operation. These contracts cross component boundaries and belong in early foundation work.

## Request and response flow

Upstream [HTTP app startup][http-app] provisions matchers/automatic-HTTPS planning before handlers and compiles primary, named and error routes. [Server entry][http-server] prepares the original/current request, identity, variables and replacer, then dispatches challenges and configured handlers.

```mermaid
flowchart LR
    Socket[Listener and protocol adapter] --> Context[Request context, deadlines and observation]
    Context --> Challenge[ACME challenge handling when applicable]
    Challenge -->|otherwise| Routes[Matchers and fallible middleware continuation]
    Challenge -->|handled| Response
    Routes --> Handler[Transform, file, template, auth or proxy]
    Handler --> Response[Headers, streamed body, trailers or upgrade]
    Routes -. error .-> Error[Configured error routes]
    Handler -. error .-> Error
    Error --> Response
    Response --> Complete[Completion, post-handler drain and resource release]
```

Matching a route is not inherently terminal: handler continuation, groups, terminal routes and typed errors determine execution. Rewrites change the current request while logs/placeholders may still need the original. Response wrappers must preserve flush, trailers, recording and upgrade capabilities. A proxy adds discovery/selection, replay/attempt policy, transport pools and upstream-outcome health accounting inside the handler boundary.

Two baseline policies need explicit foundation changes before general handlers: uploads are currently drained before static dispatch, and a response flush currently drives the I/O idle transition. Consuming/streaming handlers require body ownership before a bounded post-handler drain, and response completion distinct from intermediate flushing. HTTP/2 and HTTP/3 also require stream-scoped cancellation/limits. Existing static socket cases remain regression requirements during that integration.

## Certificates and automatic HTTPS

[Automatic HTTPS][autohttps] has two phases. During HTTP provisioning, phase 1 examines host matchers and existing certificates/configuration, then augments automation/connection policies and redirect/listener plans. After HTTP listeners start, phase 2 calls certificate management for the discovered names. [TLS automation][automation] delegates significant issuance/storage/cache work to external providers.

```mermaid
flowchart TD
    Inventory[Route names, listeners, manual certificates and explicit policies] --> Plan[Automatic HTTPS phase 1: augmentation plan]
    Plan --> Bound[HTTP/TLS challenge listeners started]
    Bound --> Activate[Automatic HTTPS phase 2: Manage discovered names]
    Activate --> Policy[Automation policy, permission and manager/issuer selection]
    Policy --> Providers[Durable storage/locks, local PKI or ACME protocol providers]
    Providers --> Cache[Shared certificate cache and resolver]
    Cache --> Handshake[Connection policy, SNI/ALPN and client authentication]
    Cache --> Maintenance[Renewal, OCSP and storage cleanup]
```

Phase 2 governs HTTP's inferred-name activation. Other consumers can request management earlier: [proxy TLS setup][proxy-tls] calls `Manage` while provisioning an automated client certificate. Full outbound TLS also consumes configured CA-pool modules, including PKI roots/intermediates. Preserve those separate timings and dependencies.

The implementation schedule uses **`SEAM-TLS-STATIC`** to verify a real static-certificate/ClientHello/ALPN backend with real storage/module context before full TLS integration. It explicitly excludes managed issuance, PKI-derived pools, automatic HTTPS and advanced TLS. Listener/HTTP/PKI/automation work can consume this narrow verified profile. Full `INT-tls-handshake` waits for real PKI and certificate automation; full `INT-proxy-transports` waits for full TLS. A static handshake or mock issuer cannot establish those broader integrations. This phase split avoids an artificial scheduling cycle without hiding the real runtime relationships.

## Turning the map into concurrent work

The 28 `SPEC-*` packets characterize fields, defaults, errors, lifecycle/resources, external boundaries and oracle cases. Independent specification/corpus work can run broadly. Implementers then consume the smallest accepted interface with exact version/digest, an exclusive write scope and concrete acceptance commands. Leaf work can use declared doubles; component verification requires real providers, an independently reviewed integrated head and matching evidence.

Use [the planning queries](../../planning/README.md) to locate ready packets, then have the coordinator assign ownership and capacity. Registry/workspace/lockfile/CI aggregation and shared dispatch wiring have one integration owner. Keep future fixtures inert until explicit feature activation. General interfaces and broad language/protocol packets need refinement before dispatch; the 28 components are architectural responsibilities, not a requirement for 28 crates or 28 simultaneous builds.

[core]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go
[publish]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go#L363-L400
[run]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go#L415-L674
[standard]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/standard/imports.go
[http-standard]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/standard/imports.go
[http-app]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/app.go
[http-server]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/server.go
[autohttps]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/autohttps.go
[automation]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/automation.go
[proxy-tls]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/httptransport.go#L798-L876
