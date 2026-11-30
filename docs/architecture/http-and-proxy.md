# HTTP, handlers, and reverse proxy

This dossier describes Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`. Every source link is pinned to that revision. Rust ownership paths below are proposals for creating independent work areas, not existing APIs or completed modules.

The current Rust server implements a deliberately narrow HTTP/1 static-response path. Its method/path/host matchers, transport limits, logs, and counters are partial implementations of larger Caddy subsystems. Existing successful comparisons remain required regressions throughout the changes described here.

**Integration barrier:** establish request context, fallible middleware, and streaming body/response contracts before independent proxy, file, auth, encoding, or template agents edit production handler code. Today `ConnectionApp` drains an upload before dispatch and passes `Body::empty()` onward. The I/O adapter also transitions to idle on a response flush. Those policies must become handler-aware and response-completion-aware; neither is a valid general streaming contract.

## request-context

**Role and Rust status:** supplies per-request state shared by routing, handlers, errors, logs, and proxy attempts. **Partial:** Rust currently passes method, URI, Host, peer/server metadata, and metrics; it has no complete Caddy replacer, variable, original-request, or request-context model.

**Pinned source:** [server.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/server.go) (`prepareRequest`, `Server.ServeHTTP`); [replacer.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/replacer.go); [vars.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/vars.go) (`GetVar`, `SetVar`, `VarsMiddleware`). Core replacer behavior is a separate dependency.

**Flow:** server entry constructs context and the replacer, records the original request, and initializes route-group/variable state; handlers mutate the current request and add values; subsequent handlers, response processing, and error routes resolve values at their appropriate execution point. Access logging can retain original request properties despite rewrites.

**Inputs/outputs:** socket/TLS metadata, original/current request, server/config generation, cancellation, variables, errors, regex captures, and authenticated/upstream identity. Placeholders must distinguish unknown, unset, explicitly empty, and lazily evaluated values.

**Resources and cancellation:** context belongs to one request, while immutable provisioned configuration belongs to a generation. Subrequests need a defined fork policy, recursion budget, cancellation parent, and shared versus isolated fields; mutable request state must never leak between concurrent requests.

**Rust seam/ownership:** propose `caddy-http/src/context/` for HTTP state and a core-owned replacer interface. One integrator owns the context envelope; other agents add namespaced providers through agreed extension points.

**Parity and acceptance:** verify original/current URI and Host after rewrites, capture replacement/invalidation, auth/user/error values, virtual requests, and no cross-request contamination. Compare known-placeholder versus replace-all behavior rather than assuming every brace is interpolation.

**Parallel leaves:** HTTP placeholder providers, variable operations, original-request snapshots, trusted-client identity, and regex-capture providers can proceed separately after the envelope and naming rules freeze.

## http-engine

**Role and Rust status:** owns HTTP application provisioning, request dispatch, response/error flow, and listener lifecycle. **Partial:** bounded HTTP/1 serving exists; full middleware, error routes, named/subroutes, response recording, protocol selection, and reload integration do not.

**Pinned source:** [app.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/app.go) (`App.Provision`, `Validate`, `Start`, `Stop`); [routes.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/routes.go) (`RouteList.Compile`, `wrapRoute`); [caddyhttp.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/caddyhttp.go) (`Handler`, `MiddlewareHandler`, `RequestMatcherWithError`); [responsewriter.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/responsewriter.go).

**Flow:** provision TLS/events and automatic-HTTPS phase 1/matchers, then handlers and primary/error/named routes; validate addresses; bind/wrap listeners and select protocols; start certificate management after listeners are available. Request entry wraps deadlines/logging/context, handles ACME challenges, then invokes primary and, when needed, error routes.

**Routing semantics:** handlers may call a fallible `next`; matching a route does not itself terminate the request. Groups permit only the first matching route in a group, `terminal` replaces continuation, and matcher errors enter error handling. `subroute.go`, `invoke.go`, and `staticerror.go` are part of this contract.

**Inputs/outputs and resources:** accept a streaming body and produce headers, body frames, trailers, or an upgrade transfer. Response wrappers must preserve flushing, status observation, buffering choices, and upgrade capabilities. Unread-body drain belongs after handler use; idle begins after real response completion, not an arbitrary intermediate flush.

**Rust seam/ownership:** propose integrator-owned `pipeline/`, `body/`, and `response/` modules. Existing `runtime.rs`/`io.rs` remain single-owner integration files until those contracts stabilize. Bind resources and background tasks to configuration generations and explicit cancellation owners.

**Parity and acceptance:** multiple handlers/fallthrough, groups/terminal/named/error routes, informational responses, HEAD/204/304/CONNECT, body/trailer ownership, disconnect/half-close, startup rollback, deadline restoration, and reload/drain. Preserve existing static-response upload-timeout/Expect cases while enabling streamed uploads.

**Parallel leaves:** after the barrier, route compilation, typed errors, response recording, protocol adapters, PROXY listener support, and lifecycle conformance can have distinct owners. HTTP/2 and HTTP/3 require stream-scoped cancellation/limits; do not reuse HTTP/1 connection deadlines across multiplexed requests.

## http-matchers

**Role and Rust status:** classify requests and expose matcher-produced context. **Partial:** method, ASCII literal/whole-label host, and selected normalized/escaped path patterns exist. The remaining matcher families and several valid path/host forms are unsupported.

**Pinned source:** [matchers.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/matchers.go); [ip_matchers.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/ip_matchers.go); [celmatcher.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/celmatcher.go); [urlpatternmatcher.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/urlpatternmatcher.go); `vars.go`, `ip_range.go`, and `fileserver/matcher.go` also contribute modules.

**Flow:** deserialize/provision matcher modules and compile static artifacts; evaluate sets against current request/context; AND matcher kinds, OR sets and a kind's alternatives; publish captures or return a typed matching error. Dynamic values resolve at request time.

**Inputs/outputs:** method, normalized/raw path, authority, repeated headers/query values, protocol/TLS metadata, socket/trusted-client IP, variables, filesystem view, and expression environment; return match/no-match/error plus documented capture/variable changes.

**Resources and cancellation:** provisioning bounds compiled artifacts; matching must have bounded evaluation cost. File/discovery-dependent operations require cancellation and must not introduce hidden blocking I/O on runtime workers. Expression evaluation requires explicit complexity/resource policy.

**Rust seam/ownership:** one owner splits current `caddy-core/src/matcher.rs` into an HTTP-aware matcher interface and leaf modules, preserving present fixtures. Subsequent owners write distinct `matchers/header_query`, `regex`, `ip`, `not`, `cel`, `url_pattern`, and `file` areas.

**Parity and acceptance:** null/empty/absent distinctions, repeated values, normalization/escaping and platform rules, IDNA, regex capture names and Unicode semantics, forwarded-IP trust, nested negation, CEL functions/types/errors, and URLPattern grammar. A Rust regex or expression library is a candidate dependency, not evidence of language equivalence.

**Parallel leaves:** basic header/query/not, regex/captures, IP/trust, CEL, URLPattern, and file matchers. File matchers wait on filesystem/context contracts; TLS matchers wait on connection metadata, not necessarily completed certificate automation.

## http-transforms

**Role and Rust status:** mutate requests/responses or invoke alternative handling. **Partial:** literal static responses exist; headers, rewrite, map/vars handlers, full static error behavior, interception, request-body operations, route timeouts, and named-route invocation do not.

**Pinned source:** [headers/headers.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/headers/headers.go) (`HeaderOps`); [rewrite/rewrite.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/rewrite/rewrite.go) (`Rewrite`); [intercept/intercept.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/intercept/intercept.go); `map/map.go`, `requestbody/requestbody.go`, `timeouts/timeouts.go`, `staticresp.go`, `staticerror.go`, `subroute.go`, and `invoke.go`.

**Flow:** request-side mutations run before `next`; response operations wrap the downstream response and may defer work until headers/status are known. Interception chooses the first matching response handler, then substitutes status/body handling; it is not merely a request-side redirect.

**Inputs/outputs:** current/original request, placeholder resolver, repeated header maps, query/path structure, response matcher/status/header view, body ownership, and fallible continuation. Rewrites must preserve the distinction between visible original request and internal routing state.

**Resources and cancellation:** replacement bodies must update framing; overflow errors must remain recognizable when error routes read the body. Route timeout/minimum-rate overrides must restore previous settings instead of stacking wrappers that race to reset one socket deadline. Interception/buffering needs explicit bounds.

**Rust seam/ownership:** independent `handlers/headers/`, `rewrite/`, `map/`, `vars/`, `request_body/`, `timeouts/`, and `intercept/`; common registration and public-contract edits belong to an integrator.

**Parity and acceptance:** deferred/default header operations, query escaping/repetition, method/body rewrites, map lazy outputs, static-response placeholder modes, typed 413 errors, nested deadline restoration, response matcher precedence, and errors after partial output. Test transformations combined with file/proxy/encode handlers, not only in isolation.

**Parallel leaves:** headers, rewrite, map/vars, request-body limits/replacement, route deadlines, and intercept can proceed after context/pipeline seams freeze. Caddyfile directive translation is a separate adapter-owned packet.

## file-serving

**Role and Rust status:** register filesystems, resolve paths/files, serve representations, and list directories. **Not started:** the current static-response handler does not read files.

**Pinned source:** root [filesystem.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/filesystem.go); [modules/caddyfs/filesystem.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyfs/filesystem.go) (`Filesystems`); [fileserver/staticfiles.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/fileserver/staticfiles.go) (`FileServer`); `fileserver/matcher.go` (`MatchFile`), `browse.go`, `browsetplcontext.go`, and `caddyhttp.go` (`SanitizedPathJoin`).

**Flow:** resolve root/filesystem placeholders; sanitize the request-to-filesystem join; stat/open; apply hide/index rules; choose directory browsing or a file; perform canonical redirects when the original filename was not internally rewritten; negotiate precompressed/conditional/range handling; stream content or pass through/return an error.

**Inputs/outputs:** named filesystem registry, site root, current/original path, file metadata/reader, selected file/path-info placeholders, request conditions/ranges, negotiated representation, and fallible `next`.

**Resources and cancellation:** file handles close on completion/disconnect; blocking filesystem operations have an explicit execution policy; large files and directories must not create unbounded request buffers. Root is not a sandbox: symlink semantics are part of the contract. Hide patterns are filesystem-path and case-sensitive, not an access-control boundary.

**Rust seam/ownership:** a filesystem registry/reader contract owned separately from `handlers/files/serve/`, `handlers/files/browse/`, and `matchers/file/`. Shared metadata and precompressed-representation interfaces must freeze before those leaf agents integrate.

**Parity and acceptance:** HEAD/GET/ranges, validators and sidecar ETags, canonical redirects after rewrite, index names, directory listing/sorting/escaping, pass-through, hidden files, permissions, Unicode and symlinks. Native Windows tests must cover alternate data streams, 8.3 aliases, trailing dots/spaces, and separator differences.

**Parallel leaves:** registry/local filesystem, file matcher/try-file selection, file-response semantics, directory browse, and representation selection. Keep fixtures in isolated temporary roots and preserve upstream attribution for copied test material.

## compression

**Role and Rust status:** negotiate and transform encoded representations while preserving response semantics. **Not started.**

**Pinned source:** [encode/encode.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/encode.go) (`Encode`, response writer, `Encoding`, `Precompressed`); [encode/gzip](https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/gzip); [encode/zstd](https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/zstd); [encode/brotli](https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/encode/brotli).

**Flow:** inspect Accept-Encoding preferences and configured order; wrap downstream output; delay the encode decision until status/content/header/length conditions are known; transform headers and stream encoded bytes; flush/finalize the encoder while respecting bodyless/CONNECT responses.

**Inputs/outputs:** request encoding preferences, response predicates, body stream and flush events, encoder factory/settings, Content-Encoding/Vary/ETag/length/range metadata, and precompressed sidecar descriptors.

**Resources and cancellation:** maintain bounded staging and encoder buffers, preserve backpressure, and release encoder state on cancellation/error. An intermediate flush is not final response completion. SSE and incremental responses require their actual bypass/flush behavior.

**Rust seam/ownership:** one negotiation/representation owner plus distinct gzip and zstd backends. File precompression consumes a shared descriptor contract; common response wrappers remain engine-owned.

**Parity and acceptance:** `encode_conformance_test.go`, `encode_harness_test.go`, `sse_test.go`, q-factors/order, minimum length, existing encodings, weak/strong ETag treatment, Vary, HEAD/1xx/204/304/CONNECT, flush boundaries and errors. Compare semantic decompression where encoder byte output is not guaranteed identical.

**Parallel leaves:** negotiation, response-state wrapper, gzip, zstd, and precompressed variants. Stock Brotli support is `http.precompressed.br`; do not plan or claim a stock `http.encoders.br` dynamic encoder.

## templates

**Role and Rust status:** evaluate templates over selected downstream responses and expose Caddy's template functions. **Not started.**

**Pinned source:** [templates/templates.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/templates/templates.go) (`Templates`, `executeTemplate`); [templates/tplcontext.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/templates/tplcontext.go) (`TemplateContext`, function map); `frontmatter.go`, `frontmatter_fuzz.go`, and template tests.

**Flow:** provision template/function configuration; selectively buffer downstream responses by MIME type; evaluate with request/root/header context; perform includes/virtual requests as needed; replace body and invalidate representation headers; propagate typed errors to error routes.

**Inputs/outputs:** Go `text/template` syntax, configured delimiters, Sprig and Caddy functions, front matter, filesystem/include access, virtual HTTP requests, response metadata, and a rendered byte stream or error.

**Resources and cancellation:** rendering needs a documented buffer/output policy, include/recursion limits, and cancellation for virtual requests/I/O. Do not silently change trusted-template capabilities or leak environment/secret values into logs. Unlimited upstream buffering options require an explicit compatibility decision, not silent clamping.

**Rust seam/ownership:** separate language evaluator/function compatibility from HTTP response integration. Proposed `handlers/templates/language/`, `functions/`, and `response/` owners consume frozen filesystem/context/virtual-request and recorder APIs.

**Parity and acceptance:** Go grammar, pipelines/control flow, delimiters, escaping/stringification, Sprig/Caddy function inventory, include behavior, front matter and errors; MIME selection and error-header cleanup; HEAD/CONNECT/bodyless status lengths; removal of ETag/range/Last-Modified after rendering. A convenient Rust template engine is not automatically equivalent.

**Parallel leaves:** grammar/AST conformance, pure functions, filesystem functions, virtual HTTP/include functions, front matter, and response integration. Each leaf must declare supported functions and unsupported syntax rather than imply total template compatibility.

## authentication

**Role and Rust status:** authenticate requests, preserve challenges/errors, and publish authenticated/candidate identity to later handlers. **Not started.**

**Pinned source:** [caddyauth/caddyauth.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/caddyauth/caddyauth.go) (`Authentication`, `Authenticator`, buffered response isolation); [basicauth.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/caddyauth/basicauth.go); `bcrypt.go`, `argon2id.go`, provider/Basic tests and hash command integration.

**Flow:** provision provider/hash configuration; authenticate using request/response context; preserve the successful provider's headers and continue; otherwise expose candidate/error values and deliver the proper challenge or typed unauthorized error. Multi-provider handling isolates unsuccessful provider responses with bounded buffers.

**Inputs/outputs:** credentials, provider configuration/hash values and cache policy, request/context, challenge headers/status, authenticated user metadata, and error-route placeholders. Provider ordering guarantees must be recorded rather than inferred from a Go map's incidental iteration order.

**Resources and cancellation:** password checking needs bounded concurrency/CPU/memory and cache lifecycle/invalidation policy. Never log plaintext credentials. Response isolation must preserve wrapper capabilities and avoid replaying a failed provider over a successful handler response.

**Rust seam/ownership:** independent `handlers/auth/basic/`, password-hash implementations, cache/lifecycle, and provider-interface/challenge-isolation owners after context/error/response contracts freeze. Use maintained cryptographic primitives; do not implement hashing algorithms from scratch.

**Parity and acceptance:** Basic header parsing, known password-hash vectors, cache behavior, user/error placeholders, 401/WWW-Authenticate/error routes, successful next-handler behavior, candidate metadata, and concurrent authentication. Exercise challenge isolation with mock providers and label any custom Go oracle build explicitly.

**Parallel leaves:** Basic provider, bcrypt/argon2id integration, bounded verification/cache, and provider response isolation. Stock provides HTTP Basic plus hash modules; broader provider-extension tests are not evidence obtainable from the unmodified stock binary alone.

## proxy-core

**Role and Rust status:** orchestrate a reverse-proxy request across transport, upstream choice, retries, streaming, and response handling. **Not started.**

**Pinned source:** [reverseproxy/reverseproxy.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/reverseproxy.go) (`Handler.Provision`, `ServeHTTP`, `prepareRequest`, `proxyLoopIteration`, `reverseProxy`, `LoadBalancing.tryAgain`, `refuseIncremental`, `normalizeIncrementalRequest`); [streaming.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/streaming.go) (`flushInterval`); `reverseproxy/copyresponse.go`, `reverseproxy/admin.go`, and the shared HTTP-level [incremental.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/incremental.go) (`IsIncremental`).

**Flow:** clone/prepare the proxy request; retain original Host/headers and body replay state; obtain upstreams and select a host on each attempt; expand dial/upstream placeholders; reset and apply per-attempt transport/user header operations; round trip; invoke response handlers or stream/copy/upgrade; classify outcome before retry/health accounting.

**Inputs/outputs:** untouched original request plus proxy copy, streaming/replayable body, transport, upstream source/selector, header/rewrite policy, deadlines, response matcher/routes, and generation cancellation; produce a response/upgrade or typed error with proxy placeholders.

**Resources and cancellation:** do not buffer uploads by default; replay requires actual body safety, not merely a method check. Bound retry duration/count and queue/pool/buffer resources. Disconnect cancels upstream work without penalizing backend health; reload owns pooled connections and upgraded stream close-delay behavior.

**Rust seam/ownership:** freeze separate request policy, attempt/transport result, replayable-body, selector/source/health, and response/upgrade interfaces. One `proxy/orchestrator` owner integrates them; agents work in request/header, retry, streaming, and response leaf directories rather than all editing one handler.

**Parity and acceptance:** existing upstream `headers_test.go`, `hopheaders_test.go`, `retries_test.go`, `handleresponse_test.go`, `request_trailers_test.go`, `client_disconnect_test.go`, `buffering_test.go`, `streaming_test.go`, and `incremental_test.go`. Include dial-versus-response retries, 499 cancellation accounting, no penalty/retry after a successful round trip followed by handler error, SSE/flush timing, WebSocket/extended CONNECT, and unread-body reuse safety.

**Parallel leaves:** request preparation/trust, retry orchestration, response/copy handlers, streaming/upgrades, and proxy admin visibility. `forward_auth` is Caddyfile expansion over proxy/header behavior, not a separate stock runtime handler; its adapter packet depends on these primitives.

## proxy-transports

**Role and Rust status:** perform upstream I/O with pooling, name resolution, TLS, protocol negotiation, and transport-specific limits. **Not started:** downstream HTTP/1 serving is not an upstream client implementation.

**Pinned source:** [reverseproxy/httptransport.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/httptransport.go) (`HTTPTransport`, `TLSConfig`); [addresses.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/addresses.go); [modules/internal/network/networkproxy.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/internal/network/networkproxy.go) (`ProxyFromURL`, `ProxyFromNone`); capability interfaces are in `reverseproxy.go`.

**Flow:** provision resolver/dialer/proxy/TLS/protocol/pool settings; compute per-attempt dial metadata; acquire/reuse or open a connection; exchange streaming headers/body/trailers; release a reusable connection only after protocol-safe completion; retire generation resources during cleanup.

**Inputs/outputs:** dial address/network, upstream request and cancellation, TLS/SNI/trust/client identity, resolver/proxy policy, timeouts, framing requirements, and transport capability metadata; return upstream response/stream plus an error category useful to retry logic.

**Resources and cancellation:** bound per-host/global pools, pending acquisition and response headers; propagate downstream cancellation; discard poisoned/incomplete connections; explicitly handle dial fallback, body/header/write stalls, TLS errors and cleanup. Public certificate issuance is unnecessary for transport tests.

**Rust seam/ownership:** independent HTTP-client adapter, pool/dialer, TLS-client integration, address/resolver, and outbound proxy-policy owners behind the transport ABI. Hyper/Tower versus Pingora selection is an ADR supported by this contract, not a reason to adopt a second unrelated server pipeline.

**Parity and acceptance:** local controlled origins for pooling/reuse, Host versus TLS SNI, certificate validation/client auth, Unix addresses, cancellation/partial I/O, hop headers/trailers, proxy environment isolation and configured override; explicit matrices for upstream HTTP/1.1, HTTP/2, h2c and experimental h3.

**Parallel leaves:** address parsing/dialer, HTTP/1 exchange/pooling, TLS client, HTTP/2/h2c, HTTP/3, and network-proxy policies. Stock transitive modules include `caddy.network_proxy.url` and `.none`; defaults derived from environment are part of the observable contract.

## proxy-upstreams

**Role and Rust status:** discover upstreams, share availability/load state, select a host, and maintain health. **Not started.**

**Pinned source:** [reverseproxy/hosts.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/hosts.go) (`Upstream`, `Host`, `DialInfo`); [upstreams.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/upstreams.go) (`SRVUpstreams`, `AUpstreams`, `MultiUpstreams`); [selectionpolicies.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/selectionpolicies.go); `healthchecks.go` and source/selector interfaces in `reverseproxy.go`.

**Flow:** provision static pools/source/selector/health settings; obtain dynamic upstreams per attempt, potentially resetting cached discovery after failure; provision shared host state; select an available/non-overloaded host; track in-flight requests, failures and health changes; expire state and cancel background probes with its owner.

**Inputs/outputs:** stable upstream identities/addresses, DNS/cache results, availability/load observations, request attributes, selection state, health outcomes, and retry feedback; return selected dial metadata or a no-upstream outcome.

**Resources and cancellation:** define host-state lifetime across handlers/config generations, bounded caches/failure history, DNS/probe budgets and deterministic test clocks. Active health checks do not apply to dynamic upstreams; cancellation must stop probes and avoid leaked request/load counters.

**Rust seam/ownership:** separate `proxy/upstream/state`, `proxy/balance`, `proxy/discovery`, and `proxy/health` areas. Integration depends on frozen identity, availability, selection and transport-outcome APIs, not a finished monolithic proxy implementation.

**Parity and acceptance:** stock policies random, weighted_round_robin, random_choose, least_conn, round_robin, first, ip_hash, client_ip_hash, uri_hash, query, header and cookie; test distributions/invariants where exact random sequences are unspecified. Controlled DNS fixtures cover A/AAAA/SRV/multi, ordering, refresh/reset and static fallback; health fixtures cover expiry, thresholds, overload and cancellation.

**Parallel leaves:** policy families, DNS/source composition, host state, active checks and passive accounting. A circuit-breaker extension namespace/interface exists, but no stock concrete breaker registration was found; do not count a hypothetical breaker implementation as stock compatibility work.

## fastcgi

**Role and Rust status:** proxy HTTP requests to FastCGI applications, including PHP script/environment conventions. **Not started.**

**Pinned source:** [reverseproxy/fastcgi/fastcgi.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/fastcgi/fastcgi.go) (`Transport`, `RoundTrip`, `buildEnv`, `splitPos`); [fastcgi/client.go](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/fastcgi/client.go); `record.go`, `header.go`, `reader.go`, `writer.go`, `pool.go`, and `caddyfile.go`.

**Flow:** provision network/timeout/environment/root/split configuration; derive script filename/path-info and CGI environment; obtain a FastCGI connection; encode request records/parameters/body; read stdout/stderr/end records; translate status/headers/body into the proxy response and release/close resources.

**Inputs/outputs:** HTTP request/context, trusted root/filesystem view, script/path rules, CGI environment and framing/content-length requirements; return upstream response/trailers or a transport-classified failure. `php_fastcgi` adapter behavior composes file matching, rewrite and proxying; it is broader than this transport.

**Resources and cancellation:** explicit caps on records, parameter/header/body buffers, stderr capture and connection pools; cancellable reads/writes and poisoned-connection disposal. A length-requiring transport must negotiate buffering/rejection with proxy core instead of assuming HTTP chunked framing.

**Rust seam/ownership:** independent wire codec, environment/script-path builder, client/pool, and HTTP transport adapter owners behind the same proxy transport ABI. Filesystem/path and request-context interfaces are prerequisites; ordinary HTTP pooling must not be reused without FastCGI framing guarantees.

**Parity and acceptance:** controlled local FastCGI responders plus `contentlength_test.go`, `responselength_test.go`, `request_trailers_test.go`, `redirect_test.go`, `incremental_test.go`, and Windows cases. Test split-path Unicode confusion, missing/extra records, content-length lies, partial cancellation, stderr limits and reuse after errors. `splitPos` is intentionally ASCII-only; Unicode casefolding would introduce an execution bypass.

**Parallel leaves:** record codec/golden vectors, CGI environment/path mapping, pooled client, and proxy adapter; adapter-owned PHP directive expansion follows the constituent runtime features. Preserve the MIT-derived attribution noted in upstream script-splitting code if translating that algorithm.

The material integration risks are body/response ownership, middleware continuation and error semantics, hidden protocol behavior supplied by Go libraries, shared generation cleanup, and compatibility languages such as CEL/Go templates. Parallel implementation begins behind reviewed contracts; an agent's leaf tests do not establish compatibility of the assembled pipeline.
