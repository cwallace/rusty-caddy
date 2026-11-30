# Routing and resource limits

The reference remains Caddy v2.11.9 at the commit in `upstream.json`. The implementation was checked against its [matcher source](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/matchers.go), [path-cleaning helpers](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/caddyhttp.go), [server fields](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/server.go), and [default provisioning](https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/app.go). Behavior comparisons run both binaries separately on loopback.

## Matcher inventory

| Matcher | Supported behavior | Explicit exclusions |
| --- | --- | --- |
| `method` | Configured tokens uppercased; request token compared exactly; GET does not imply HEAD | Dynamic placeholders |
| `host` | ASCII exact names/IPs, case-insensitive; request port and IPv6 brackets removed; `*` matches exactly one dot-separated label; duplicates rejected case-insensitively | Unicode/IDNA configuration, partial-label wildcards, placeholders |
| `path` | Case-insensitive exact paths; decoded percent escapes; dot-segment cleanup; trailing slash preservation; duplicate slashes collapsed unless the pattern contains `//` | Bracket classes, backslash glob escapes, placeholders; patterns over 2048 bytes |
| Path wildcards | A single trailing `*` is a prefix and may span slashes; leading `*` is a suffix; surrounding `*` is a substring; middle globs use `*`/`?` within a path segment | Regular expressions and captures |
| Escaped path patterns | `%xx` in a pattern preserves encoded-space comparisons for those bytes; `%*` preserves an encoded span; encoded patterns use segment globs rather than prefix/suffix shortcuts | Other matcher modules |

Values of one matcher kind are ORed. Kinds within a set are ANDed. Sets are ORed. Empty value lists match nothing; an empty set matches everything. Routes retain configuration order and the first matching static response terminates handling.

Examples: `/foo*` matches `/foo`, `/foobar`, and `/foo/a`; `/foo/*` does not match `/foo`. `/accounts/*/info` does not match `/accounts/a/b/info`. `/foo%2fbar` distinguishes an encoded slash from `/foo/bar` and does not match longer paths. `*.example.com` matches `a.example.com`, not `a.b.example.com`.

Windows normalization also folds backslashes and trims trailing dots/spaces on each path component, preserving navigation segments before cleanup. This follows the pinned source; current differential CI runs Caddy on Linux, while Rust tests run on Linux/macOS/Windows. Native Windows oracle coverage is still needed before claiming equivalent Windows handling for all inputs.

Globs are compiled at provisioning into bounded, non-backtracking regexes. URI decoding and normalization operate only on the request path; query strings do not affect path matching. Invalid percent escapes are rejected before responding.

## Caddy JSON resource fields

| Server field | Default | Meaning |
| --- | --- | --- |
| `max_header_bytes` | 16384 | Configured parser budget, with Go's additional 4096-byte read allowance, including the start line |
| `read_header_timeout` | `1m` | Absolute deadline for a complete request header; progress does not reset it |
| `read_timeout` | Disabled | Hard deadline for reading headers and the request body |
| `read_idle_timeout` | `1m` | Maximum stall between body reads |
| `write_timeout` | Disabled | Hard deadline starting when request headers have been read |
| `write_idle_timeout` | `1m` | Maximum stall between socket writes |
| `idle_timeout` | `5m` | Wait for the next request on a keepalive connection |

Timeouts accept signed integer nanoseconds or duration strings using `ns`, `us`, `µs`, `μs`, `ms`, `s`, `m`, `h`, and Caddy's `d` unit, including compound/fractional forms. Zero restores the field's Caddy default; negative durations disable it. Explicit null and floating-point JSON numbers are rejected. Nonpositive `max_header_bytes` restores the 16 KiB default rather than disabling the budget. Configured header budgets above one MiB and more than 64 listeners are rejected by this preview.

The initial header deadline begins when a socket is admitted. After a response flush, idle timeout applies until four bytes of the next request arrive, then a fresh header/read deadline starts, following net/http's keepalive transition. Idle wait is independent of the write-stall timer. Checks assert generous timing bounds and closure rather than matching scheduler-dependent nanoseconds.

Hyper parses HTTP/1. The surrounding I/O adapter enforces deadlines without implementing a second HTTP parser. Header size/count/read buffers are bounded. Individual socket writes are capped at 64 KiB so slow-reader deadlines can be enforced between chunks. Response bytes are shared after provisioning rather than copied per request.

Unread request data is drained without accumulation, up to net/http's 256 KiB reuse threshold. Larger uploads close the connection after the response. An unread `Expect: 100-continue` upload gets the final response without requesting a body. This prevents leftover upload bytes from being reinterpreted as another request. Malformed-body error responses are not claimed byte-for-byte equivalent to Caddy.

## Rust admission and observability controls

`--max-connections` is a Rust CLI extension, not a fabricated Caddy JSON field. It defaults to 256, accepts 1–65535, and shares a semaphore across all configured servers/listeners. Saturation closes new accepts without spawning connection tasks. OS backlog/transient accepts are outside this admitted-connection count. HTTP/1 processing is serial per admitted connection, bounding concurrent application requests as well. Accept loops own their connection tasks, so cancellation and the ten-second shutdown deadline release sockets and permits.

`--access-log` emits request events with actual socket peer, server name, method, path (without query), status, and handler duration. `--log-json` selects JSON tracing output on stderr. Set `RUST_LOG=info` if your environment filters informational events. These are Rust observability controls rather than Caddy log-schema compatibility. Handler duration is not full response transmission time, and request events do not imply every byte reached the client.

`BoundServer::metrics()` exposes approximate atomic snapshots for accepted/active/rejected connections, parsed requests, application 4xx/5xx responses, I/O timeouts, and connection errors. Successful shutdown emits numeric counters. This adds no management or public metrics endpoint; Caddy/Prometheus metrics compatibility remains later work.

## Verification

Run the Rust suite, `scripts/compatibility.py`, `scripts/protocol.py`, and `scripts/observability.py`. The property suite runs 512 cases each for escaping/case invariants, restrictive matcher composition, arbitrary Unicode patterns, and arbitrary configuration bytes. It is fuzz-smoke coverage, not continuous coverage-guided fuzzing.

Socket regressions cover missing/duplicate Host, invalid headers/escapes, header-budget boundaries, fixed/chunked body reuse, Expect handling, slow headers, initial versus subsequent deadlines, keepalive idle waits, stalled uploads, stalled responses, and independent write/idle timers. Rust tests additionally cover shared connection caps, permit recovery, cancellation, metrics, and forced shutdown of stalled uploads with read deadlines disabled. Exact error-body/framing parity and full protocol conformance remain outside this milestone.
