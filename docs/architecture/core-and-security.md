# Core, lifecycle, storage, and security dossiers

Reference: Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`. Source links below are pinned to that revision. Dependency versions come from its [go.mod](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/go.mod).

“Upstream” describes inspected behavior. “Proposed seam” describes a Rust design to settle through the interface-contract process; these are not existing Rust APIs. Current Rust status refers to the HTTP-only preview at `72affeb`, not completion of the upstream subsystem. Each packet needs a behavior dossier, tests against its pinned reference, and real integration evidence before its compatibility status changes.

## core-config

**Role and current status.** Own the raw configuration, validated runtime generations, activation, rollback, persistence, and shutdown. Rust currently parses/provisions a strict HTTP JSON subset once at startup; it has no mutable raw tree, runtime reload, persistence/resume, or general app supervisor.

**Pinned sources.** [caddy.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go): `Load`, `changeConfig`, `indexConfigObjects`, `unsyncedDecodeAndRun`, `run`, `provisionContext`, `finishSettingUp`, `Validate`, `unsyncedStop`. [admin.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/admin.go): `unsyncedConfigAccess`, `ConfigSettings`.

**Upstream flow.** Serialize raw-tree changes; check conditional-write preconditions; apply path mutation; encode and detect no-op; index `@id` metadata; remove metadata for strict typed decoding. Provision/start a candidate; finish identity, remote-admin and loader setup; return the candidate to the caller; publish its context; then stop/clean the old generation and optionally autosave. Failed loads restore the raw-tree representation; `Validate` provisions without starting and then cleans up.

**Contract and lifecycle.** Inputs include raw JSON, path operation, conditional hash, force-reload flag and persistence policy. Outputs include active generation, raw JSON/index, validation errors and persisted config. Partial starts must stop already-started candidate apps; provisioning failures cancel/clean candidate resources. Old requests may retain old-generation resources until drained.

**Important side effect.** `provisionContext` opens logging/storage and may replace the local admin listener **before** app startup. After apps start but before active-context publication, `finishSettingUp` establishes remote identity/admin and dynamic loaders. Do not summarize the complete upstream operation as a side-effect-free atomic swap. Specify app-traffic rollback separately from admin-listener and persistence behavior.

**Ordering evidence.** In pinned `caddy.go`, `unsyncedDecodeAndRun` calls `run` at line 363. `run` starts apps at lines 443–463 and calls `finishSettingUp` at line 475 before returning at 476. The caller publishes `currentCtx` at lines 368–372, stops the old generation at 375, and autosaves at 377–400. Loader registration/initial fetching can occur before publication, while applying a pulled config is scheduled separately and serialized by the config mutation lock.

**Proposed seam.** A raw-tree mutation engine returns a candidate; a generation supervisor owns prepare/start/commit/retire operations, cancellation and cleanup. Persistence consumes only the successful representation. Only the integration owner changes activation wiring shared by apps.

**Risks and evidence.** Test stale `If-Match`, duplicate IDs, equivalent/no-op versus forced config, failed late startup, autosave errors, validation cleanup, identical-port reload and traffic surviving rejection. Port the relevant cases from `caddy_test.go`, `context_test.go` and `admin_test.go` into isolated config/API oracle fixtures. No-downtime behavior must be measured with old requests in flight.

**Parallel split.** Raw-tree/ID operations, persistence/resume, and supervisor failure-injection tests can proceed independently against a frozen transaction facade. Supervisor activation depends on module lifecycle and listener leases; those integrations cannot be marked complete using mock-only results.

## module-lifecycle

**Role and current status.** Connect namespaced configuration modules to typed behavior, shared context, cleanup and event propagation. Rust has closed configuration/handler enums and owned HTTP tasks; it has no Caddy-style general registry or app context.

**Pinned sources.** [modules.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules.go): `ModuleInfo`, `ModuleID`, `RegisterModule`, `Provisioner`, `Validator`, `CleanerUpper`. [context.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/context.go): `NewContextWithCause`, `LoadModule`, `LoadModuleByID`, `App`, `AppIfConfigured`, `FileSystems`. [caddyevents/app.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyevents/app.go): `Subscribe`, `ShouldEmit`, `Emit`; event values originate in `caddy.go:Event`/`NewEvent`.

**Upstream flow.** Register unique IDs and side-effect-free constructors; decode module bytes strictly; provision children/dependencies; validate; register the instance for context cleanup. Partially provisioned or invalid modules receive cleanup. App lookup can lazily instantiate an absent app with default config; `AppIfConfigured` instead reports absence. Failed app loads are remembered.

**Contract and lifecycle.** Inputs are module ID, JSON, host capability and generation context; output is a typed provisioned instance or contextual error. Context carries module ancestry, cancellation, logging, storage, metrics and filesystem access. Constructors must not acquire runtime resources. Specify cleanup ownership on success, provisioning error, validation error and generation cancellation.

**Events are synchronous.** Subscriptions can select event name and origin ancestry, including catch-all subscriptions. Handlers can influence an operation; cancellation is observed during propagation. `ShouldEmit` avoids unnecessary handshake-path work. Replacing this with an asynchronous notification queue would change behavior.

**Proposed seam.** Typed Rust factory registries plus explicit capability traits, a generation-scoped service context, and a synchronous operation-event contract. Preserve module IDs/config discriminators where supported; do not promise Go ABI compatibility. Use capability handles to avoid reproducing Go reflection and cyclic concrete app references.

**Risks and evidence.** Test constructor/ID rejection, namespace/discriminator decoding, null/unknown modules, nested failure cleanup, implicit app creation, failed-app caching and event ordering/veto/cancellation. Source tests include `context_test.go`, `modules_test.go` and `modules/caddyevents/app_test.go`; add resource-count assertions and handshake-path event benchmarks.

**Parallel split.** Registry decoding, context/resource lifecycle, and events can have separate owners once shared error/cancellation/event types are frozen. Filesystem registry, placeholders and metrics providers need capability contracts rather than parallel edits to one context implementation.

## listeners

**Role and current status.** Interpret network addresses and own listeners across startup, reload, wrappers and shutdown. Rust supports numeric TCP addresses/`:port`, initial atomic binding, connection caps/deadlines, owned tasks and bounded shutdown. It does not share listeners across generations or support Caddy's complete address/network surface.

**Pinned sources.** [listeners.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/listeners.go): `NetworkAddress`, `ParseNetworkAddressWithDefaults`, `ListenAll`, `ListenQUIC`, `RegisterNetwork`, `ListenerWrapper`, `PacketConnWrapper`. [listen.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/listen.go), platform-specific `listen_*` files, and [usagepool.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/usagepool.go) implement shared-resource behavior.

**Upstream flow.** Parse network/host/port ranges, obtain registered or built-in listeners, apply wrappers in defined order, and lease shared resources to configurations. Reloaded generations can overlap on the same address. QUIC has shared listener/TLS state and packet wrappers separate from stream/TLS listener wrappers.

**Contract and lifecycle.** A listener lease owns one generation's use, not necessarily the underlying socket. Closing a lease must release that use while preserving other generations' traffic; last-user destruction releases the actual resource. Cancellation must interrupt pending accepts and respect connection drain semantics. Wrapper position relative to TLS is observable.

**Proposed seam.** Address specification/parser, keyed listener resource pool, stream/packet lease capabilities, and wrapper stages. Keep listener ownership separate from application request handling and TLS certificate management. Define cross-platform unsupported network forms explicitly.

**Risks and evidence.** Exercise same-port reload, old keepalive requests, final-lease close, failure rollback, duplicate addresses/ranges, Unix socket cleanup, descriptor/network variants, wrapper order and QUIC handover. Start from `listeners_test.go`, `listeners_port_span_test.go`, `listen_test.go`, `usagepool_test.go` and platform tests; observe connection outcomes, not merely successful binds.

**Parallel split.** Address parsing and pure range fixtures can proceed while another owner builds lease/pool logic. Stream wrappers and QUIC wrappers can follow separate adapters. Only the listener integration owner changes the accept-loop boundary currently in `crates/caddy-http/src/runtime.rs`.

## storage

**Role and current status.** Persist keys, certificates, account/coordination state and other module assets. Rust currently reads a config file and writes test/baseline artifacts; it has no Caddy/CertMagic storage capability. The HTTP filesystem registry is a different abstraction.

**Pinned sources.** [storage.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/storage.go): `StorageConverter`, `AppConfigDir`, `AppDataDir`, defaults. [filestorage.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/filestorage/filestorage.go): `FileStorage.CertMagicStorage`. The actual interface and file backend live outside Caddy in [CertMagic v0.25.6 storage.go](https://github.com/caddyserver/certmagic/blob/v0.25.6/storage.go) and `filestorage.go`.

**Upstream flow.** Select global storage or the filesystem default; modules can override storage, including per-automation-policy storage. Caddy's filesystem module adapts configuration into CertMagic's backend. Storage namespaces, metadata and distributed locks coordinate higher-level jobs such as issuance, not every ordinary read/write.

**Contract and lifecycle.** Keys have component-based path/prefix semantics. Define store/load/delete/exists/list/stat, missing-key behavior, completed-write visibility, cancellation and thread/process concurrency. Deleting a missing key succeeds; prefix deletion/listing differ from naive string prefixes. Lock ownership/release, stale-lock recovery, filesystem permissions and atomic persistence require explicit decisions and tests.

**Proposed seam.** Backend-independent key/value and lease/lock interfaces with typed errors, a filesystem implementation, and injectable failure/clock facilities. Treat compatibility of existing Caddy data layout as a separate, testable promise; an in-memory substitute does not establish restart or cluster compatibility.

**Risks and evidence.** Test concurrent/process writes, restart persistence, prefix boundaries, incomplete writes, permission/disk-full failures, canceled locks and holder death. Run both implementations against disposable storage fixtures; inspect persisted semantic content without requiring equal random private-key bytes. Pin the external backend behavior before claiming storage compatibility.

**Parallel split.** Key/metadata/lock conformance tests, memory/failure backend and filesystem backend can proceed after the trait contract is frozen. Storage migration tooling, garbage collection and certificate/account key-layout compatibility are distinct packets; the TLS team consumes the interface rather than modifying backend internals.

## tls-handshake

**Role and current status.** Decide how a TLS connection is negotiated and which existing certificate/client-auth policy applies. Rust has no TLS transport, certificate resolver, handshake policy or mTLS support. Choosing a TLS library does not complete this subsystem.

**Pinned sources.** [connpolicy.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/connpolicy.go): `ConnectionPolicies.Provision`, `TLSConfig`, `ConnectionPolicy`, `ClientAuthentication`. [matchers.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/matchers.go), `certselection.go`, `capools.go`, `tls.go` and the certificate loader files provide selection/loading. Session ticket services are in `sessiontickets.go`, `standardstek/` and `distributedstek/`; ECH is in `ech.go`.

**Upstream flow.** Load unmanaged certificates during TLS provisioning; provision matchers and prebuild connection policies. At ClientHello, select the first matching policy, obtain/select a certificate, negotiate ALPN/versions and enforce client-auth verification. Certificate acquisition is delegated to automation/managers rather than embedded in every policy.

**Contract and lifecycle.** Inputs include ClientHello/SNI, policy list, certificate/cache handles, client-auth pools/verifiers and cancellation context. Outputs include a negotiated connection or handshake failure plus authenticated peer metadata for HTTP. Define ownership and replacement of loaded keys, trust pools, resolver snapshots and session-ticket services across generations.

**Proposed seam.** A backend-neutral immutable policy/certificate-resolution contract, with a reviewed TLS-backend adapter. Preserve SNI/IDNA, first-match ordering, fallback/default name and ALPN semantics independently of library defaults. Public/private key material must not leak through logs or cross-packet debug output.

**Risks and evidence.** Test no/unknown SNI, wildcard/IDNA selection, invalid key pairs, chain loaders, protocol/ALPN mismatch, mTLS verification and HTTP SNI/Host protections. Use pinned `connpolicy*_test.go`, `matchers_test.go`, `capools_test.go` and leaf loader tests, native Caddy plus an independent TLS client. Ticket rotation/distribution and ECH interoperability require later explicit gates.

**Parallel split.** Policy matching, certificate loaders/resolvers and client-auth pools can proceed against frozen handles and synthetic identities. Backend wiring owns the HTTP/TLS boundary. Ticket-key providers and ECH publication are separate packets, never inferred complete from a successful static TLS handshake.

## certificate-automation

**Role and current status.** Obtain, renew, revoke, cache and retire managed identities, selecting policy/issuer/manager and coordinating work across instances. Nothing in this subsystem is implemented in Rust yet.

**Pinned sources.** [tls.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/tls.go): `TLS.Provision`, `Start`, `Stop`, `Cleanup`, `Manage`. [automation.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/automation.go): `AutomationPolicy.Provision`, `makeCertMagicConfig`; `acmeissuer.go`, `zerosslissuer.go`, `internalissuer.go`, `ondemand.go` and `certmanagers.go` are adapters. Dependency implementations include CertMagic `v0.25.6` and acmez/v3 `v3.1.7`.

**Upstream flow.** Provision subject normalization, storage, issuers and external managers; configure a shared certificate cache; load manual identities before managed ones. Group names by automation policy, honor wildcard coverage, then initiate management. Background work covers renewal/OCSP, storage cleaning and ECH tasks. Stop cancels/waits for background users before cleanup releases their resources.

**Contract and lifecycle.** Separate issuer, manager, permission, challenge solver, store, clock and event capabilities. Persist account/issuance state and retain successful certificates across generation changes. On-demand permission is operational authorization implemented by a module, not a user-confirmation prompt. Preserve its failure/denial behavior, issuer fallback, cancellation and error classification.

**External boundary.** CertMagic supplies substantial cache/renewal/storage-lock behavior; acmez supplies ACME protocol machinery. A maintained Rust ACME client may be reused, but its defaults do not establish equivalent retries, account selection, EAB, renewal information, challenge routing or lifecycle. Smallstep implements internal issuance; Tailscale and HTTP certificate managers are separate integrations.

**Risks and evidence.** Test restart/account reuse, duplicate/single-flight issuance, wildcard preference, renewal windows/backoff, issuer failover, revoked/expired chains, on-demand denial, storage failures and cancellation during generation retirement. Use fake clocks/issuers first, then a disposable local ACME CA and paired Caddy runs. Ordinary tests use isolated credentials/challenges and never contact public issuance endpoints or mutate real DNS.

**Parallel split.** Scheduler/cache policy, ACME adapter, on-demand permissions/managers and maintenance can proceed behind frozen traits. Integration requires real storage/locks and challenge handlers. Public issuance is an operational feature requiring concrete environment configuration; planning does not authorize agents to exercise it against unrelated domains.

## automatic-https

**Role and current status.** Infer HTTP/TLS configuration from served names and listeners, synthesize redirect/challenge handling, and connect HTTP startup to certificate management. Rust currently requires `automatic_https.disable = true`; it implements no inference or generated TLS/redirect configuration.

**Pinned sources.** [autohttps.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/autohttps.go): `automaticHTTPSPhase1`, `createAutomationPolicies`, `makeRedirRoute`, `automaticHTTPSPhase2`. [app.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/app.go): HTTP `Provision`/`Start`; TLS `Manage` is in `modules/caddytls/tls.go`.

**Upstream phase 1.** Provision route matchers before handlers, inspect decoded top-level host matchers, deduplicate/classify names, honor skip/disable/manual-certificate settings, and augment automation/connection policies. Determine redirect listeners and route placement with deterministic server iteration. Existing explicit configuration takes precedence.

**Upstream phase 2.** After HTTP listeners have started, initiate management for discovered names. This sequencing makes HTTP/TLS-ALPN challenge service available while certificates are obtained. HTTP and TLS therefore depend on each other through **phases**, not an undifferentiated cyclic crate dependency.

**Contract and lifecycle.** A read-only inventory of routes/listeners/manual certificates feeds a candidate plan: generated routes/listeners, normalized subjects, policy additions and registered names/ALPN. Separate pure planning from acquiring listeners or issuing identities. Failed planning must not apply half a generated configuration.

**Proposed seam.** An automatic-HTTPS planner returns an immutable augmentation plan; an integration coordinator applies it through HTTP/TLS contracts, binds/starts challenge listeners, and then calls automation. Internal/public/Tailscale classification and redirects belong in tests before issuance is integrated.

**Risks and evidence.** Golden plans plus oracle behavior for HTTP-only listeners, HTTPS-only listeners without explicit policies, ports/binds, catch-all routes, explicit redirects, skipped names, loaded-certificate precedence, wildcard names and `.ts.net`. Verify redirects are inserted after applicable host routes and before a catch-all as defined upstream; then test end-to-end local issuance/challenges/reload. Source regressions live in `autohttps_test.go`.

**Parallel split.** Name classification, redirect-route planning and scenario corpus can proceed concurrently against a frozen inventory schema. One integration owner wires HTTP phase transitions to TLS. Do not let separate agents independently mutate the HTTP config while provisioning it.

## pki-acme-server

**Role and current status.** Provide local certificate authorities and optionally expose an ACME server backed by them. Rust has no CA generation/persistence, trust installation, internal issuer, ACME server or CA database.

**Pinned sources.** [pki.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddypki/pki.go): `PKI.Provision`, `GetCA`, `Start`; [ca.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddypki/ca.go): `CA.Provision`, `NewAuthority`, `loadOrGenRoot`, `loadOrGenIntermediate`, `installRoot`; `maintain.go`, `certificates.go`, `adminapi.go`, `command.go`. [acmeserver.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddypki/acmeserver/acmeserver.go): `Handler.Provision`, `ServeHTTP`, `openDatabase`, `Cleanup`, plus its challenge/policy files.

**Upstream flow.** Load or generate root/intermediate chains using persistent storage; validate lifetimes; make the CA available to internal issuance. Start may install its root into system trust, renew identities and run per-CA maintenance. The HTTP ACME-server handler adds account/order/challenge/database behavior and issuance policies; it is distinct from the public-ACME client.

**Contract and lifecycle.** Model CA identity and signing services, stored key ownership, intermediate renewal and database lifetime. Persist enough identity to survive restarts without changing trust anchors. Define root/intermediate lifetime constraints, signing policy, cleanup and concurrent initialization. Root material should not be retained or exposed longer than the operation needs.

**External boundary.** Pinned dependencies include Smallstep certificates `v0.30.2`, crypto `v0.91.0`, truststore `v0.13.0` and nosql `v0.8.0`. Inventory their signing, validation, database and platform behaviors separately. Reuse reviewed Rust crypto/X.509 facilities rather than creating cryptographic primitives.

**Risks and evidence.** Test custom/invalid chains, lifetime constraints, persistence, concurrent first initialization, intermediate replacement, policy denials, ACME challenge failures and database close/reopen. Source tests include `crypto_test.go`, `maintain_test.go` and `acmeserver/*_test.go`. Fixtures use disposable roots/storage and clients explicitly configured to trust those roots; test configuration disables host trust installation.

**Parallel split.** CA storage/identity, renewal, admin certificate endpoints, and embedded ACME protocol/database adapters can be separate packets. OS trust installation is an explicit platform capability and test double; no agent should invoke it as a side effect of routine local verification. Real trust-store operation belongs to the user's requested deployment scope, not this planning exercise.

## admin-api

**Role and current status.** Provide local process/configuration control and extensible admin endpoints. Rust only has CLI `run`/`validate`; it requires the admin endpoint disabled and exposes no management API.

**Pinned sources.** [admin.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/admin.go): `AdminConfig`, `newAdminHandler`, `allowedOrigins`, `replaceLocalAdminServer`, `adminHandler.serveHTTP`, `handleConfig`, `handleConfigID`, `handleStop`, `AdminRouter`. [caddyconfig/load.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/load.go) contributes `/load` and `/adapt` through the module system, not the core router alone.

**Upstream flow.** Resolve admin listener/default environment settings; install built-in and module-provided routes; apply local Host/Origin policy; dispatch API errors consistently. Config endpoints call raw-tree operations/supervisor; adaptation accepts formats by Content-Type. The default local address is `localhost:2019`; disabling admin prevents runtime API mutation.

**Contract and lifecycle.** Preserve config-path CRUD/array operations, ID traversal, conditional updates, no-op/force behavior, warning/error payloads, response codes and stop semantics. Origin omission versus an empty origin list are distinct. Local Host validation is not identical to optional Origin enforcement; Unix/descriptor/wildcard listeners change how checks apply. Listener replacement occurs during provisioning, as noted under `core-config`.

**Proposed seam.** A local admin transport/security layer invokes a narrow config/supervisor facade. Adapter execution is a separate capability. Debug/profiling/metrics routes and module-owned endpoints need explicit compatibility entries; do not silently expose unsupported or sensitive routes.

**Risks and evidence.** Use isolated addresses and persistence directories to compare valid/invalid Host/Origin, case/IPv6 variants, unsupported methods, ETags, array/ID mutations, malformed config, failed reload, disabled admin and request bounds. Existing `admin_test.go`, `admin_origin_case_test.go` and `admin_checkhost_case_test.go` are required inventory entries. Stop tests need a disposable subprocess to verify response completion and exit.

**Parallel split.** Config operations, local security/origin matching, response/error codecs and adaptation endpoints can be separate owners against the frozen facade. A single admin integration owner controls endpoint registration and listener handover. Remote mTLS administration remains separate below.

## remote-config

**Role and current status.** Establish a server identity, expose authenticated remote administration, and optionally pull future configurations. All three capabilities are unimplemented in Rust. They are separate from local API security and from ordinary reverse proxying.

**Pinned sources.** [admin.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/admin.go): `IdentityConfig`, `manageIdentity`, `RemoteAdmin`, `AdminAccess`, `AdminPermissions`, `replaceRemoteAdminServer`, `enforceAccessControls`. [caddy.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go): `finishSettingUp`, `ConfigLoader`; [caddyconfig/httploader.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/httploader.go) implements a remote loader.

**Upstream flow.** After apps start, but before active-context publication, establish identity credentials, create the remote TLS admin endpoint, and initialize configured loaders. Access is checked by verified-chain public keys and path/method permissions. Config loaders return a candidate or no-op; delay/retry loops respect context cancellation. Immediate fetching is synchronous, but applying the fetched candidate is queued to avoid recursive mutation-lock deadlock. Immediate recursively pulled configurations are rejected; loaded configurations also have persistence restrictions.

**Contract and lifecycle.** Define credential/provider and authorization interfaces separately from config retrieval/application. Path permissions use segment boundaries, not arbitrary string prefixes. Specify missing permission defaults, failed identity initialization, expired credentials, loader errors/no-op/unchanged outcomes, retry delay and shutdown. Remote identity can use certificate management, so its startup/cleanup must respect TLS/storage lifetimes.

**Proposed seam.** A remote-admin authenticated transport wraps the same supervisor facade as local admin. A separate loader returns untrusted candidate bytes to that facade; only the supervisor commits them. Preserve origin/host policy differences instead of reusing the local endpoint's browser checks as remote authorization.

**Risks and evidence.** Test authorized/unauthorized chain keys, method restrictions, path-boundary escapes, expiry/rotation, remote endpoint startup failure and credential replacement. Use fixture servers for loader redirects, errors, malformed content, no-op/unchanged responses, recursive-load prevention, retries, persistence and cancellation. No real external management endpoints are needed for these tests.

**Parallel split.** Remote authorization, identity lifecycle and HTTP config-loader behavior can proceed against mocks after their contracts freeze. Integration depends on static TLS, storage, config transactions and lifecycle supervision. Keep the local admin route/security owner separate from remote identity and loader owners, with the supervisor as their shared integration boundary.
