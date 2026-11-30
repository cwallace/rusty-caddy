# Supported configuration and behavior

Reference: Caddy **v2.11.9**, source revision recorded in `upstream.json`.

This is an allowlisted subset of Caddy JSON. Configuration outside this contract fails validation. Passing these checks does not establish that a configuration is production-ready.

| Surface | Current contract |
| --- | --- |
| Root | `admin` and `apps` required; other fields rejected |
| Admin | `{"disabled": true}` required; no management endpoint opens |
| Apps | Only `http` |
| HTTP app | Nonempty `servers` map |
| Server | `listen`, `automatic_https`, optional `routes`, and the timeout/header fields documented below |
| Automatic HTTPS | `{"disable": true}` required; HTTP only |
| Listen | Numeric IPv4/IPv6 socket address, or `:port`; port zero supported; no DNS, ranges, custom networks, or Unix sockets |
| Startup | Provision everything, bind everything, then accept; bind failure releases all earlier listeners |
| Route | Optional `match` array and exactly one `handle` entry |
| Matchers | `method` (configured tokens uppercased), `host` (ASCII literal/whole-label wildcard), and `path` (normalized and escaped matching) |
| Matcher sets | AND between matcher kinds; OR between sets and values of one kind; an empty set matches all; an empty matcher list matches none; omitted/empty `match` matches all; no implicit GET-to-HEAD matching |
| Handlers | Only `static_response`; first matching route terminates processing |
| Status | Default 200, or literal numeric/string 200–599; no informational responses or placeholders |
| Headers | Object of header names to nonempty arrays of literal values; repeated values preserved; case-colliding names rejected |
| Body | Literal UTF-8 text; conservatively reject opening braces in non-JSON text and JSON strings/keys until placeholder replacement exists |
| Content type | Explicit type preserved; nonempty JSON objects/arrays longer than two trimmed bytes use `application/json`; other nonempty bodies use `text/plain; charset=utf-8`; empty bodies add no type |
| HEAD | Same route/status/headers with no response body |
| 204/304 | Suppress body; 304 removes Content-Type |
| Unmatched requests | Empty 200 response, matching Caddy's no-handler behavior |
| Shutdown | Ctrl-C; SIGTERM on Unix; ten-second drain deadline |
| Config files | UTF-8 JSON, at most one MiB; no includes, environment expansion, or Caddyfile adapter |
| Resource settings | `max_header_bytes`, `read_header_timeout`, `read_timeout`, `read_idle_timeout`, `write_timeout`, `write_idle_timeout`, `idle_timeout`; see [defaults and boundaries](routing-resource-limits.md) |

`Content-Length`, `Transfer-Encoding`, `Connection`, `Trailer`, and `Upgrade` response configuration is currently rejected. HTTP framing belongs to the transport. Header names/values and methods are validated during provisioning. Response header placeholders are rejected.

## Intentional differences

- `Server` defaults to `Rusty-Caddy` so the experimental implementation identifies itself. A configured Server header can override it.
- The preview requires explicit disabling of admin and automatic HTTPS, even for configs where upstream Caddy could infer an HTTP-only setup.
- The preview rejects some valid Caddy configurations to keep the supported subset narrow and explicit: unknown fields, unsupported modules, multiple handlers per route, bracket/backslash path globs, Unicode/IDNA host configuration, route groups, terminal flags, placeholders, 1xx statuses, and advanced network addresses. Explicit null matcher lists/timeouts are rejected rather than treating them as defaults.
- Rust limits configuration to 64 listeners, one MiB of configured header budget, and 2048 bytes per path pattern. `--max-connections` defaults to 256 and is a Rust extension outside Caddy JSON. Access logs and counters are Rust observability APIs, not Caddy log/metrics schema compatibility.
- Listener reuse/reload, persistent configuration, Caddyfile support, automatic HTTPS, reverse proxies, file serving, HTTP/2, HTTP/3, and Go plugin compatibility are not implemented.

## Verification boundary

The JSON fixtures in `tests/compatibility/` run through both binaries using `scripts/compatibility.py`. It compares status, body bytes, Content-Type, and explicitly selected headers including repeated values. It requires Caddy v2.11.9 and checks that started processes terminate successfully. Each process uses a temporary working directory and isolated Caddy data/config directories.

Date, Server identity, wire header ordering/casing, and general transfer framing differences are excluded from the JSON fixture comparisons. `scripts/protocol.py` separately checks header-budget boundaries, invalid headers/Host/URI cases, fixed/chunked request-body draining and pipelining, Expect handling, initial/subsequent headers, keepalive idle waits, and stalled reads/writes. Invalid-request response bodies/framing and exact timer firing times are not compared. Socket behavior is checked against native Caddy on macOS arm64 and Linux amd64; Windows normalization is implemented from the pinned source and tested in Rust, but has no native Windows Caddy oracle in CI. This is not full HTTP conformance coverage or a global compatibility percentage.
