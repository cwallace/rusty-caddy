# Supported configuration and behavior

Reference: Caddy **v2.11.9**, source revision recorded in `upstream.json`.

This is an allowlisted subset of Caddy JSON. Configuration outside this contract fails validation. Passing these checks does not establish that a configuration is production-ready.

| Surface | Current contract |
| --- | --- |
| Root | `admin` and `apps` required; other fields rejected |
| Admin | `{"disabled": true}` required; no management endpoint opens |
| Apps | Only `http` |
| HTTP app | Nonempty `servers` map |
| Server | `listen`, `automatic_https`, and optional `routes` |
| Automatic HTTPS | `{"disable": true}` required; HTTP only |
| Listen | Numeric IPv4/IPv6 socket address, or `:port`; port zero supported; no DNS, ranges, custom networks, or Unix sockets |
| Startup | Provision everything, bind everything, then accept; bind failure releases all earlier listeners |
| Route | Optional `match` array and exactly one `handle` entry |
| Matchers | Only `method`, a list of literal HTTP method tokens; no implicit GET-to-HEAD matching |
| Matcher sets | OR between sets; an empty set matches all; an empty method list matches none; omitted/empty `match` matches all |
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

`Content-Length`, `Transfer-Encoding`, `Connection`, `Trailer`, and `Upgrade` response configuration is currently rejected. HTTP framing belongs to the transport. Header names/values and methods are validated during provisioning. Response header placeholders are rejected.

## Intentional differences

- `Server` defaults to `Rusty-Caddy` so the experimental implementation identifies itself. A configured Server header can override it.
- The preview requires explicit disabling of admin and automatic HTTPS, even for configs where upstream Caddy could infer an HTTP-only setup.
- The preview rejects some valid Caddy configurations to keep the supported subset narrow and explicit: unknown fields, unsupported modules, multiple handlers per route, path/host matchers, route groups, terminal flags, placeholders, 1xx statuses, and advanced network addresses.
- Listener reuse/reload, persistent configuration, Caddyfile support, automatic HTTPS, reverse proxies, file serving, HTTP/2, HTTP/3, and Go plugin compatibility are not implemented.

## Verification boundary

`tests/compatibility/cases.json` is run through both binaries by `scripts/compatibility.py`. It compares status, body bytes, Content-Type, and explicitly selected headers including repeated values. It requires Caddy v2.11.9 and checks that started processes terminate successfully.

Date, Server identity, Content-Length, Transfer-Encoding, wire header ordering/casing, and protocol version differences are excluded. These exclusions are not claims of equivalence; framing and connection-level verification must expand before proxy or production use. The harness currently exercises HTTP/1.1 with valid requests. It does not measure all of Caddy or produce a global compatibility percentage.
