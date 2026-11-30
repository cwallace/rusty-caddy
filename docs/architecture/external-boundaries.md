# External behavior and replacement decisions

Porting `caddyserver/caddy` does not by itself reimplement the behavior supplied by Go or its dependencies. This chapter records the important boundaries exposed by Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`. Source links use that exact revision. Version numbers come from the pinned [go.mod][gomod] and machine-readable [dependency inventory](../../planning/upstream-dependencies.json).

The inventory contains **167 requirements**, preserving direct/indirect annotations and source lines. It is a triage inventory, not a resolved release-binary SBOM, a count of required Rust crates, or evidence that every transitive library exposes a Caddy feature. Go standard packages are additional dependencies outside that count. The `go 1.26.0` directive is not the compiler identity of the oracle binary. Record the actual reference build/platform alongside every experiment.

The current Rust baseline (`72affeb`) already uses Tokio/Hyper and related HTTP/CLI/observability crates. The decisions below are **proposed evaluation work**; this plan selects no new TLS, QUIC, ACME, language or exporter backend. All shared interface contracts remain proposed. The [subsystem index](README.md) separates existing capabilities from future work.

## Triage and decision record

Each specification owner should trace the relevant pinned requirement through a Caddy call site into the external implementation/version before defining the replacement contract. Classify requirements as observable product behavior, supporting implementation, test/tool/build-only, optional/custom-provider reachability, or unnecessary after the Rust architecture changes. Indirect status alone establishes none of these categories. Retain source/test attribution when adapting fixtures.

For each family, the owner records:

1. The exact fields/defaults/errors and wire, file, language or lifecycle semantics actually consumed by Caddy.
2. Candidate reuse, adapter or focused implementation options; supported platforms/features; maintenance, licenses, unsafe/FFI and resource implications. Workspace `unsafe_code = "forbid"` does not certify dependencies.
3. A bounded interoperability probe with the pinned Caddy, an independent client/provider, negative cases, cancellation and resource bounds.
4. An ADR choosing the backend and explaining semantic gaps, wrapper responsibilities and intentional exclusions. A compatible protocol implementation may still need substantial Caddy policy/lifecycle code.
5. Acceptance cases and owning packets. Doubles enable consumer coding; real-provider evidence is required to verify the supported profile.

The family descriptions below identify inspected Caddy boundaries. They do not assert that every external implementation has already been fully characterized.

## Go runtime, HTTP, URL, JSON and operating-system contracts

**Observed boundary.** [HTTP server entry][http-server], [application/listener setup][http-app], [outbound transport][http-transport], [configuration core][core] and [listener pooling][listeners] use Go `net/http`, `net`, `net/url`, `encoding/json`, contexts, timers, files and synchronization. `golang.org/x/net v0.60.0` also supplies HTTP/2 and HTTP validation helpers. The runtime supplies scheduling, garbage collection and platform-specific network/filesystem behavior; reproducing goroutines or Go object layout is unnecessary.

**Decision and ownership.** Core, HTTP, listeners and proxy owners must define observable contracts above the established Tokio/Hyper baseline. An HTTP stack ADR may compare alternatives, but independent workers cannot replace the transport globally. Keep parsing/cryptography in established implementations and write Caddy-specific adaptation/policy around them.

**Probe.** Request-target/Host validation, escaped/raw paths and queries, repeated headers, body/Expect/drain/reuse behavior, 1xx/HEAD/bodyless responses, trailers/upgrades, half-close, deadlines and multiplexed cancellation. Characterize JSON unknown/duplicate fields, omission/null/zero, number/duration handling and errors separately from Rust serialization defaults. Test Unix/Windows path/socket/signal differences and generation resource release. Equal status/body alone is insufficient.

## TLS, X.509 and backend capability

**Observed boundary.** [Connection policies][connpolicy] and [CA pools][capools] use Go `crypto/tls` and `crypto/x509`; [outbound TLS][http-transport] uses the same ecosystem for trust and client certificates. [Binary root fallback][fallback-roots] imports `golang.org/x/crypto/x509roots/fallback`, so the system root pool is not the only upstream trust input. ECH additionally uses `cloudflare/circl v1.6.5` HPKE/KEM and `x/crypto` serialization helpers in [ech.go][ech].

**Decision and ownership.** TLS owners evaluate maintained backends against required policies, certificate parsing/selection, platform trust, client authentication, tickets, ECH and QUIC integration. The ADR must identify unsupported backend capabilities explicitly. A rustls evaluation is an option, not an accepted selection or a certificate-management implementation.

**Probe.** Unknown/no SNI, wildcard/IDNA/default/fallback names, ALPN/version/cipher negotiation, chain/SAN/name constraints, expiry, trust-source combinations, client-auth modes and reload/rotation. Pin time/root inputs and inspect backend verification errors. Full transport acceptance includes PKI-derived CA pools and `client_certificate_automate`; the static TLS bootstrap excludes these features.

## CertMagic, certificate storage and maintenance

**Observed boundary.** `github.com/caddyserver/certmagic v0.25.6` is used throughout [TLS lifecycle][tls], [automation policy][automation] and [storage.go][storage]. Caddy's [file-storage module][file-storage] wraps CertMagic storage rather than implementing its backend. CertMagic supplies substantial shared cache, acquisition/renewal, OCSP, maintenance and distributed-storage/locking behavior that is absent from this repository's own source tree.

**Decision and ownership.** Certificate and storage agents separate cache/resolution, issuer/manager/permission, challenge, clock/event and durable-store contracts. Reuse protocol/crypto libraries where suitable; retain explicit Caddy policy, shared ownership, cancellation and maintenance scheduling. Decide whether existing Caddy data/key layout compatibility and migration are supported; do not imply it from the same root directory name.

**Probe.** Restart/account/key reuse, incomplete/disk-full writes, permissions, list/prefix/delete/stat behavior, independent-process locks, holder death/expiry, concurrent single-flight issuance, generation overlap, cache eviction, renewal/OCSP/backoff and cleanup. A memory store or a one-process mutex cannot verify durable/distributed compatibility.

## ACME clients, issuers and certificate managers

**Observed boundary.** [ACME issuer][acme] adapts CertMagic and `github.com/mholt/acmez/v3 v3.1.7`; [ZeroSSL issuer][zerossl] uses `github.com/caddyserver/zerossl v0.1.6`. [Certificate managers][managers] include HTTP and `github.com/tailscale/tscert` integration. Issuers create identities; managers can return existing identities; on-demand permission is a separate gate. Tailscale service availability and external API/account behavior are part of their integration boundary.

**Decision and ownership.** Evaluate maintained Rust ACME machinery against account persistence/selection, EAB, challenges, profile/settings, preferred chains, renewal information, revocation and issuer fallback. A successful ACME order is only one part of Caddy automation. Keep HTTP manager transport, permission checks and Tailscale adapters independently replaceable.

**Probe.** Disposable ACME CA, HTTP-01/TLS-ALPN-01/DNS-01, order/account error classes, retry/backoff/rate limits, denial before issuance, unreachable permission services and concurrent requests. Separate HTTP automatic-HTTPS phase-2 activation from consumers that call `Manage` during provisioning. Tests use owned local services/credentials, without public issuance or real DNS updates.

## Smallstep local PKI, embedded ACME and trust stores

**Observed boundary.** [CA lifecycle][pki-ca], [internal issuer][internal-issuer] and [embedded ACME handler][acme-server] delegate to `smallstep/certificates v0.30.2`, `go.step.sm/crypto v0.91.0`, `smallstep/nosql v0.8.0` and `smallstep/truststore v0.13.0`. Database support includes `go.etcd.io/bbolt v1.5.0`. Embedded ACME is an HTTP issuance service with accounts/orders/challenges/policy/database state, distinct from an outbound ACME client.

**Decision and ownership.** PKI agents need a maintained signing/encoding implementation, explicit CA identity/intermediate renewal, policy and persistence contracts, and an ACME-server architecture. Determine which database and persisted-format behaviors need migration. The transitive presence of cloud/KMS/TPM/SQL libraries does not promise those features in stock Caddy or require implementing their entire ecosystems.

**Probe.** Stable roots across restart, lifetime/path constraints, concurrent initialization, intermediate rollover, requested name/IP policy, account/order persistence and failed/locked database cleanup. Replace the host trust installer with an injected fixture adapter for routine tests; separately characterize platform outcomes. A temporary test root and an actual system trust-store installation are different effects governed by the task's authorization.

## Matcher languages, regex and URLPattern

**Observed boundary.** [CEL matcher][cel] uses `cel.dev/cel-go v0.32.0`; [URLPattern matcher][urlpattern] uses `github.com/dunglas/go-urlpattern v1.0.0`. Ordinary regex/capture/replacement behavior also depends on Go's standard regex semantics and Caddy [matcher extensions][matchers]. The URLPattern dependency graph includes WHATWG URL and regex machinery; a generic URL or regex crate is not automatically equivalent.

**Decision and ownership.** Language agents inventory the accepted grammar, types/overloads, matcher macros, placeholder rewrite timing, captures and error rules. Compare available Rust interpreters/engines by a pinned conformance corpus; record any compatibility adapter or bounded unsupported syntax before accepting an ADR. Preserve limits on compile/evaluation work.

**Probe.** CEL null/missing/error/type/short-circuit cases, custom request functions, conversion and macro errors; URLPattern component defaults, base/relative URLs, escaping/Unicode/captures; regex anchors/classes/named captures and replacement syntax. Never substitute a similarly named language silently.

## Templates, Sprig, Markdown and front matter

**Observed boundary.** [Template context][template-context] uses Go `text/template`, `Masterminds/sprig/v3 v3.3.0`, `yuin/goldmark v1.8.6`, Goldmark highlighting and `alecthomas/chroma/v2 v2.27.0`. [Front matter][frontmatter] uses `BurntSushi/toml v1.6.0` and `gopkg.in/yaml.v3 v3.0.1` alongside JSON. These TOML/YAML imports implement template front matter; their presence does not make them stock server-configuration adapters.

**Decision and ownership.** Template owners evaluate Go-language compatibility separately from Markdown/rendering reuse. Preserve pipelines, variable/function calls, missing-key/type/coercion/error behavior and the exposed Sprig/Caddy function set. A different template engine or automatic escaping policy changes output and needs an explicit compatibility decision.

**Probe.** Delimiters/blocks/pipelines, Sprig functions, original request/placeholder access, include/import/read-file, front-matter types and malformed input, Markdown extensions/highlighting and HTML output. `httpInclude` is an internal virtual request and needs recursion/cancellation/body/response contracts. Do not replace it with an uncontrolled network request.

## Compression, precompressed files and representation metadata

**Observed boundary.** [Gzip][gzip] and [Zstandard][zstd] use `github.com/klauspost/compress v1.20.1`; encoding/file serving decide negotiation and response wrapping. Stock [Brotli support][brotli] registers **precompressed `.br` files**, not a dynamic Brotli encoder. Module names therefore need capability-level reading, not assumed codec parity.

**Decision and ownership.** Encoding owners evaluate maintained streaming codecs with Caddy's levels, minimum sizes, flush/reset/close and cancellation semantics. Decide whether byte-for-byte output matters or decoded content plus representation metadata is the contract. Keep codec selection separate from `file_server` range/ETag/precompressed precedence.

**Probe.** Accept-Encoding/q-value negotiation, Vary, bodyless/HEAD responses, streaming errors, pooling/reset, buffers under backpressure, Range/conditional requests and transformed content length/ETag. Preserve precompressed-vs-dynamic capability reporting and explicit gaps.

## DNS, network metadata and upstream selection

**Observed boundary.** [Dynamic upstreams][upstreams] use Go `net.Resolver` for A/AAAA/SRV, with Caddy caches/refresh/grace/reset and configured resolvers. `github.com/libdns/libdns v1.1.1` defines DNS-provider interfaces used by [TLS][tls], [ACME][acme] and [ECH publishing][ech]; provider implementations are separate plugins. `miekg/dns` appears transitively and must be traced before assigning behavior. [Selection policies][selection] use `cespare/xxhash/v2 v2.3.0` for some deterministic mappings.

**Decision and ownership.** DNS/provider, proxy and TLS owners agree on resolver, record and refresh/cancellation contracts. Separate resolving upstreams from changing DNS records for ACME/ECH. Hash-based mapping may require preserving the exact algorithm/input encoding; random policies need distribution/invariants rather than matching a random sequence.

**Probe.** A/AAAA/SRV ordering/filtering, custom resolvers, failures/stale cache/grace, context cancellation, hash stickiness and reset. Controlled DNS fixtures exercise propagation/cleanup without real provider credentials. Stock provider interfaces do not imply that every community DNS plugin is shipped or reimplemented.

**Adjacent protocol boundaries.** [PROXY listeners][proxyprotocol] and outbound transport use `pires/go-proxyproto v0.15.0`; [incremental HTTP][incremental] and proxy status use `dunglas/httpsfv v1.1.1`. Probe trusted-peer policy, malformed/partial headers and deadlines, structured-field parsing/serialization, and protocol-specific support rather than using permissive string parsing.

## QUIC and HTTP/2–HTTP/3 interaction

**Observed boundary.** [Listener pooling][listeners], [server dispatch][http-server] and [outbound transport][http-transport] integrate `quic-go/quic-go v0.63.0`, HTTP/3/qlog and transitive QPACK. Go `x/net/http2` and TLS ALPN are separate HTTP/2 dependencies. These protocols have stream/connection lifetimes beyond the HTTP/1 preview.

**Decision and ownership.** A shared transport/TLS ADR evaluates maintained Rust QUIC/HTTP/3 implementations and their backend/version compatibility. Listener and proxy agents own different adapters against the same accepted capabilities. Define multiplexed limits, stream reset/cancellation, UDP/shared-listener leases, resumption/0-RTT policy, diagnostics and upgrade support explicitly.

**Probe.** Independent clients/origins, ALPN selection, connection migration/reuse where supported, flow control/QPACK bounds, resets/trailers, failed handshakes, reload with active streams and per-protocol feature refusals. A real static TLS seam starts integration; it does not certify QUIC or advanced TLS.

## Logs, metrics, tracing and exporter lifecycle

**Observed boundary.** [Logging][logging] uses `go.uber.org/zap v1.28.0`; [file writing][filewriter] delegates rotation to `DeRuina/timberjack v1.4.8`. [Metrics][metrics] use `prometheus/client_golang v1.24.1`; [tracing][tracing] and metrics/exporters use OpenTelemetry API/SDK `v1.46.0` and contrib `v0.71.0`, with HTTP/gRPC/protobuf transport dependencies.

**Decision and ownership.** Observability owners separate Caddy schemas/filter/redaction/sampling/rotation behavior from Rust log, metric and trace libraries. Reuse established telemetry protocols while explicitly modeling provider reuse, reference counts, environment configuration, flush/shutdown, errors and bounded labels/queues. Rust `tracing` log output does not implement distributed-tracing middleware or Caddy's synchronous event app.

**Probe.** Structured fields, original/current request values, credential filtering, write failures/slow sinks/rotation, Prometheus/OpenMetrics negotiation and label cardinality, propagation/sampling and local OTLP collectors. Assert provider cleanup across repeated reloads and cancelled streams. Normalize only documented time/random fields.

## Authentication, CLI, platform and test/build dependencies

**Observed boundary.** [Password providers][auth] use `golang.org/x/crypto v0.57.0` bcrypt/Argon2; [CLI construction][commands] uses Cobra `v1.10.2`/pflag `v1.0.10`. [Main startup][main] uses automaxprocs/automemlimit to tune the Go runtime. Standard OS APIs and `x/sys` cover platform integration. Testify/difflib and Go tooling appear among testing/build requirements rather than automatic runtime features.

**Decision and ownership.** Auth owners reuse maintained password verification primitives, preserving encoded formats, parameter validation, caching, cancellation and CPU/memory budgets. CLI/platform owners characterize commands/flags/defaults/output, terminal/environment/signals/services and process control independently of the CLI framework. Go GC/CPU tuning knobs need a Rust operational design; their direct translation has no equivalent meaning.

**Probe.** Known hash vectors and malformed/expensive parameter bounds, authentication challenges/context; stdout/stderr/exit/help/completion, env/stdin/file precedence, resume/watch/signals/platform services. Keep storage import/export and package/self-update behavior explicit. Go package builds, xcaddy and arbitrary Go plugin ABI compatibility are separate product/extension decisions.

The [release/extensions dossier](config-and-operations.md#release-extensions) owns the final resolved Rust dependency/license/provenance and feature profile. Before promotion, check the remaining 167-entry inventory for untriaged reachable behavior and omissions. This chapter's families are an investigation map; they cannot replace exact-head real-provider integration and release evidence.

[gomod]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/go.mod
[core]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go
[http-server]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/server.go
[http-app]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/app.go
[http-transport]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/httptransport.go
[listeners]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/listeners.go
[connpolicy]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/connpolicy.go
[capools]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/capools.go
[fallback-roots]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/x509rootsfallback.go
[ech]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/ech.go
[tls]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/tls.go
[automation]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/automation.go
[storage]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/storage.go
[file-storage]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/filestorage/filestorage.go
[acme]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/acmeissuer.go
[zerossl]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/zerosslissuer.go
[managers]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/certmanagers.go
[pki-ca]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddypki/ca.go
[internal-issuer]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddytls/internalissuer.go
[acme-server]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddypki/acmeserver/acmeserver.go
[cel]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/celmatcher.go
[urlpattern]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/urlpatternmatcher.go
[matchers]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/matchers.go
[template-context]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/templates/tplcontext.go
[frontmatter]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/templates/frontmatter.go
[gzip]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/gzip/gzip.go
[zstd]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/zstd/zstd.go
[brotli]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/brotli/brotli_precompressed.go
[upstreams]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/upstreams.go
[selection]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/selectionpolicies.go
[proxyprotocol]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/proxyprotocol/listenerwrapper.go
[incremental]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/incremental.go
[logging]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/logging.go
[filewriter]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/logging/filewriter.go
[metrics]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/metrics.go
[tracing]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/tracing/tracer.go
[auth]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/caddyauth
[commands]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/commands.go
[main]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/main.go
