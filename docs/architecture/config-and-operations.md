# Configuration, operations, and verification dossiers

Reference: Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`.
Source links below are pinned to that commit. These dossiers describe upstream behavior and proposed Rust boundaries, not completed Rust features.
The current Rust implementation is the scoped HTTP-only preview described in [compatibility.md](../compatibility.md).
New package boundaries, interfaces, exporter choices, and build-extension mechanisms require their own contract/decision tasks before implementation.

## caddyfile

**Role and current status.** Caddyfile is a configuration language and HTTP configuration compiler. Rust status: **not started**; current `run`/`validate` accept the strict JSON subset only. Producing JSON for a module is separate from being able to provision or serve that module.

**Pinned source.** [Adapter registry][adapters]: `Adapter`, `RegisterAdapter`, `GetAdapter`, `JSONModuleObject`; [warning model][warnings]: `Warning`; [Caddyfile adapter][cf-adapter]: `Adapter.Adapt`, `FormattingDifference`, `UnmarshalModule`, `ServerType`; [lexer][cf-lexer]: `Tokenize`, `Token`, `finalizeHeredoc`; [parser][cf-parser]: `Parse`, `replaceEnvVars`, `doImport`, `expandImportsInBlock`; [cursor][cf-cursor]: `Dispenser`; [import graph][cf-importgraph] and [argument expansion][cf-importargs]; [formatter][cf-format]: `Format`.
HTTP compilation lives in [httptype.go][cf-http] (`ServerType.Setup`, `extractNamedRoutes`, `buildSubroute`, `compileEncodedMatcherSets`), [addresses.go][cf-address] (`ParseAddress`, listener/site association), [directives.go][cf-directives] (`RegisterDirective`, `RegisterHandlerDirective`, `RegisterGlobalOption`, `sortRoutes`), plus `options.go`, `serveroptions.go`, `shorthands.go`, `tlsapp.go`, and `pkiapp.go` in the same directory.

**Flow, inputs, outputs, and lifetime.**

1. Copy input and expand `{$ENV}`/defaults **before lexing**; expansion can change token boundaries. Preserve file/line, quoting, heredoc and import-origin information.
2. Tokenize whitespace-sensitive text, quoted/backtick strings, comments and heredocs; parse sites, snippets and named routes. Expand file/glob/snippet imports and arguments with relative source resolution and cycle detection.
3. HTTP compilation processes globals, shorthand placeholders, named matchers and registered directives. It associates sites with listener interfaces/protocols and constructs HTTP, TLS, PKI and other app JSON.
4. Sort ordinary directives using the configured order and matcher specificity; preserve explicit `route` order and mutually exclusive `handle` grouping. Site/listener consolidation must not expose a private-interface site on another listener.
5. Return JSON plus structured warnings or a source-aware error. Formatting warnings follow adaptation. The temporary parse/compiler state belongs to one adaptation; global-option order from a previous invocation must not leak into the next.
6. Only a separate strict-decode/provision/validate step determines runtime support. `adapt --validate` requests that extra step; plain adaptation does not start applications.

**Proposed seams and parallel leaves.** Freeze token/source-span, warning, environment/filesystem resolver, adapter-result and directive-emission contracts first. Then separate lexer; token cursor/structural parser; import graph/argument expansion; formatter; address normalization; HTTP compilation/order; individual directive parsers. A formatter and oracle characterization can begin without a runtime module registry. Directive parsers can emit agreed JSON against doubles while runtime handlers are developed elsewhere. Registry/order aggregation stays coordinator-owned.

**Acceptance and risks.** Use upstream `lexer_test.go`, `dispenser_test.go`, `parse_test.go`, `formatter_test.go`, `importgraph_test.go` and lexer/formatter fuzz targets as provenance. The pinned adaptation directory contains **270 files, including `.txt`**: its [driver][adapt-driver] reads every non-directory entry, splitting input and expected JSON/error on `----------`. Supporting import files and environment inputs belong in isolated case fixtures. Compare JSON objects semantically while retaining array order, omissions/nulls and types; formatter output is a separate byte contract. Assert warnings and source locations, not just successful output. Never pass unsupported runtime settings through as if validated.

## cli-platform

**Role and current status.** Bootstrap configuration, expose inspection/convenience commands, and control a running process. Rust status: **partial**: foreground `run`, subset `validate`, help/version, Unix interrupt/termination handling and Rust-specific runtime/log options exist. Caddy command/flag/default/output parity, reload/resume/watch/background control and platform-service integration are **not started**.

**Pinned source.** [Command registry][cli-commands]: `Command`, `RegisterCommand`, `Commands`; [Cobra bridge][cli-cobra]: `WrapCommandFuncForCobra`; [input/bootstrap][cli-main]: `Main`, `LoadConfig`, `isCaddyfile`, `watchConfigFile`, `loadEnvFromFile`; [command functions][cli-funcs]: `cmdRun`, `cmdStart`, `cmdStop`, `cmdReload`, `cmdAdaptConfig`, `cmdValidateConfig`, `cmdFmt`; [storage commands][cli-storage]; [signals][cli-signals], `sigtrap_posix.go`, `sigtrap_nonposix.go`; [Windows service handling][cli-windows]; [process notification][cli-notify].

**Flow, inputs, outputs, and lifetime.**

- Resolve flags, environment files, explicit file/stdin or adjacent `Caddyfile`, then select/adapt configuration. Record the source filename/adapter for later operations. Resume/autosave and watch have their own precedence and lifecycle rules.
- Foreground execution owns the runtime and signals. `start` spawns a child and waits for startup confirmation; `stop` sends an admin request. `reload` adapts input and sends `/load`, including force/source metadata; it is not an in-process mutation of arbitrary handler state.
- `adapt` emits JSON on stdout and warnings separately; `validate` performs provisioning validation; `fmt` has stdin, check/diff/overwrite concerns. Help/version/build-info/module listings, completion and manpage generation expose build capabilities.
- Commands can be registered by modules, beyond those in `cmd/commands.go`. Inventory `file-server`, `reverse-proxy`, `respond`, PKI/trust and other module commands as their providers are mapped.
- Process, pidfile, notification/watch tasks, open input handles and environment changes have explicit owners and cleanup. A background start must distinguish verified readiness from merely spawning a process.

**Proposed seams and parallel leaves.** Freeze command/exit/output and config-source contracts; keep command-library choice an implementation detail. Separate input resolution/env parsing; pure inspection/format/adapt commands; admin client; foreground orchestration; watcher/resume persistence; background startup; platform notification/service adapters. Admin client tests can use an isolated mock before the server API is integrated. Mutating lifecycle commands depend on the transactional config manager and protected admin contract, not on every HTTP plugin being complete.

**Acceptance and risks.** Characterize command names, defaults, flags, exit status, stdout/stderr and stdin with pinned Caddy. Existing Rust default example-file selection and additional log/connection flags are intentional differences until reviewed. Use temporary files/ports and child processes for startup failures, reload rollback, signals, resume precedence and cleanup. Test trust/system-store and package operations through isolated doubles; CI must not install system roots, replace the user's executable, or create persistent services. Product-name/version branding differences should be explicit expected differences, not blanket output normalization.

## logging-metrics

**Role and current status.** Configured operational/access logging plus runtime, HTTP, proxy and admin measurements. Rust status: **partial observability extensions only**: tracing text/JSON output, optional request-handler events, atomic runtime snapshots and shutdown counters. Caddy logging JSON, writer/encoder/filter modules, Prometheus/OpenMetrics and OTLP compatibility are **not started**; a Rust counter is not equivalent to a Caddy metric family.

**Pinned source.** [Core logging][logs-core]: `Logging`, `BaseLog`, `CustomLog`, `openLogs`, `openWriter`, `WriterOpener`; [HTTP logging][logs-http]: `ServerLogConfig`, `ExtraLogFields`; [logging modules][logs-modules]: console/JSON/journald/append/filter encoders, filters, file/net writers and extension cores. [Core metrics][metrics-core] defines admin/config-reload measurements; [HTTP metrics][metrics-http]: `Metrics`, `initHTTPMetrics`, `newMetricsInstrumentedRoute`, `provisionOTLP`, host-cardinality control; [proxy metrics][metrics-proxy]; [scrape handler][metrics-handler]: `Metrics`; [admin metrics][metrics-admin]: `AdminMetrics`.

**Flow, inputs, outputs, and lifetime.**

- Provision named log configuration, writer identity, encoder/filter, levels, selection and sampling. Module-scoped loggers and HTTP host/logger routing determine which outputs receive an entry. Access-log completion/size/status semantics differ from the current Rust handler-duration event.
- Writers may be shared across overlapping configs using resource keys; successful reload must not close a writer still used by the old/new config. Failed provisioning must release only resources it acquired. File modes, inherited directory permissions, rotation, reconnecting network writers and sink behavior are part of compatibility.
- Instrument requests/admin/proxy/config transactions into defined metric families, labels and buckets; expose configured scrape/admin routes and negotiate OpenMetrics. HTTP metrics can also push through OTLP with exporter lifecycle management.
- Per-host measurements constrain arbitrary Host-derived label cardinality; do not turn untrusted values into unbounded metric keys. The exporter/provider owns its worker tasks and flush/shutdown behavior across reloads.

**Proposed seams and parallel leaves.** Freeze a typed log-event model, writer lease, encoder/filter pipeline and measurement schema. Separate file writer/rotation; network writer; basic encoders; individual field filters; access-log extraction; label/bucket sanitization; registry/instrumentation; scrape negotiation; OTLP bridge/export. Decide the Rust exporter libraries and mapping to Caddy schemas in a contract task; do not make each agent pick its own telemetry stack. The root logging setup and shared metrics registry are integration-owner files.

**Acceptance and risks.** Snapshot deterministic fields while separately asserting time/duration semantics. Verify redaction, repeated headers/cookies, filter ordering, host cardinality, sampling, permissions, rotation/reconnect failure, slow sinks, flush and repeated reload cleanup. Exercise Prometheus/OpenMetrics negotiation and OTLP with local collectors; compare metric names/types/labels rather than incidental sample order. Existing `scripts/observability.py` establishes only the current Rust event/counter contract. It does not certify Caddy access-log or metrics parity.

## events-tracing

**Role and current status.** Module lifecycle/event hooks and distributed request tracing. Rust status: **not started**. Using the Rust `tracing` crate for log output does not implement Caddy's `events` app or `http.handlers.tracing` OpenTelemetry middleware.

**Pinned source.** [Event data][event-model]: `Event`, `NewEvent`, `ErrEventAborted`; [events app][events-app]: `App`, `Subscription`, `Subscribe`, `On`, `ShouldEmit`, `Emit`, `Handler`; [events Caddyfile adapter][events-config]: `parseApp`; [tracing module][trace-module]: `Tracing.Provision`, `ServeHTTP`, `Cleanup`; [tracing wrapper][trace-wrapper]: `openTelemetryWrapper`; [shared provider][trace-provider]: `tracerProvider.getTracerProvider`, `cleanupTracerProvider`.

**Flow, inputs, outputs, and lifetime.**

- Provision subscriber modules and bind programmatic subscriptions before startup; `Start` installs configured subscriptions and then closes registration. Match event names and origin module namespaces, with catch-all subscriptions.
- Emission is **synchronous**: propagate from a specific module namespace toward its parents and global listeners. Handlers may enrich metadata; an abort stops propagation and the emitter may change its own control flow. Do not replace this with fire-and-forget tasks or assume a guaranteed same-scope subscriber order.
- Event metadata, origin/context, cancellation, placeholder exposure, and the returned abort/result belong to the emitting call. A no-observer fast path avoids constructing expensive handshake event details unnecessarily.
- HTTP tracing extracts/propagates context, starts spans and invokes downstream handlers; attributes and configured span naming interact with request replacements. A shared provider is created lazily, reused while referenced, and flushed/shut down when its final owner releases it. Eagerly constructing discarded exporters can leak workers on reload.

**Proposed seams and parallel leaves.** Freeze event envelope/mutable metadata/abort/cancellation contracts separately from HTTP span context. Separate subscription matcher/namespace propagation; event adapter and placeholder bridge; emitter integration (including TLS); trace propagation/span formatting; exporter configuration; reference-counted provider cleanup. Event consumers can be developed against deterministic fake emitters; TLS veto integration waits for the real event contract. Exporter protocol/library choices remain future decisions.

**Acceptance and risks.** Test namespace/catch-all behavior, synchronous return of metadata, abort and ordinary-error differences, cancellation, binding lifecycle, and emitters honoring or ignoring abort exactly as documented. Use local/in-memory span exporters for propagation, parent-child relationships, attributes and errors. Stress reloads and shared provider lifetimes to catch duplicate workers or premature shutdown. Avoid holding a registry lock while invoking a handler that may re-enter the event API.

## conformance-infra

**Role and current status.** Produce independent evidence that the scoped Rust behavior agrees with the pinned reference. Rust status: **partial**: JSON HTTP fixtures, socket comparisons, property/fuzz-smoke tests, observability checks and a bounded load baseline exist. Full upstream test import, feature-aware activation, CLI/adapter/admin/TLS/proxy/platform oracles and continuous coverage-guided fuzzing are **not started**.

**Pinned source.** [Test helper][test-helper]: `Tester`, `InitServer`, `CompareAdapt`, `AssertAdapt`, `AssertLoadError`; [adaptation driver][adapt-driver]: `TestCaddyfileAdaptToJSON`; [270-file adaptation corpus][adapt-corpus]; unit/fuzz tests beside each subsystem; [integration tests][test-integration] including Caddyfile, reverse proxy, auto-HTTPS, SNI, ACME and admin interactions.

**Flow, inputs, outputs, and lifetime.**

1. Record upstream commit, source/test path, module/feature ID, binary digest, platform and input provenance. Capture reference output before implementing; distinguish an existing upstream golden from a newly observed result.
2. Run the reference and Rust in isolated working/config/data directories with separate ephemeral listeners. Keep imports, environment, local upstreams, clocks, test CAs/ACME and exporter doubles scoped to one case. Dispose of children, sockets, locks and files even on failure.
3. Compare the contract's observations: adaptation JSON/warnings, CLI output/status, HTTP behavior, connection sequences, storage effects or certificate lifecycle. Normalize only named nondeterministic fields; array order, missing fields, response ordering and security decisions stay observable.
4. Report per-case pass/fail/unsupported and retain minimized regression inputs and evidence tied to the exact integrated Rust head. Test counts are not a global compatibility percentage.

**Proposed seams and parallel leaves.** Separate source/corpus provenance import; CLI and adapter runner; JSON/request comparator; raw socket driver; fake upstream/DNS/ACME/storage/exporter services; native platform runners; property/fuzz targets; performance/soak drivers. Give each component its own corpus and ownership paths. A future feature manifest must gate activation: today's `scripts/compatibility.py` scans every JSON file in `tests/compatibility/` unconditionally. Discovery-only/future-module cases must not silently join that active suite or be hidden by a broad skip. The coordinator owns harness APIs, activation policy and CI aggregation.

**Acceptance and risks.** Validate manifests, IDs, provenance and case dependencies; reject unknown comparator exclusions. Self-test the harness with a deliberately wrong candidate so a false green is observable. Require positive and negative cases, interactions, cancellation and resource bounds; tests written by the implementer alone are insufficient for independent verification. The stock binary lacks some test-only modules used by upstream integration fixtures: declare required reference capabilities instead of mistaking a missing module for a Rust regression. Native Windows oracle coverage and continuous fuzzing remain explicit gaps. Baselines must record load/error/drop distributions and cannot qualify production from low-load smoke results.

## release-extensions

**Role and current status.** Define the distributable module set, extension authoring surface, capability reporting and operational release process. Rust status: **partial foundation only**: Cargo workspace/lockfile, pinned toolchain, Apache attribution, CI and a public source repository. Rust module registration/build profiles, packaging/self-update policy, signed/provenanced releases and Go ecosystem replacement are **not started**.

**Pinned source.** [Stock entry point][stock-main] statically imports [standard modules][stock-imports]; `modules/caddyhttp/standard/imports.go` adds HTTP modules. [Command registry][cli-commands] exposes build/module information and completion; [package operations][cli-packages]: `cmdUpgrade`, `cmdAddPackage`, `cmdRemovePackage`, `getModules`, `upgradeBuild`; `.goreleaser.yml` and [release/cross-build workflows][release-workflows] describe upstream distribution mechanics. xcaddy and third-party plugins are external projects, not implementations contained in this source tree.

**Flow, inputs, outputs, and lifetime.**

- A build selects statically linked modules; registration exposes module IDs, adapter hooks and module-added commands. Runtime config requests capabilities from that build, and unknown/disabled modules fail explicitly.
- Upstream package commands enumerate Go build/package metadata and request a replacement custom build. Those mechanics cannot operate unchanged on a Rust binary. Preserve user-visible intent only after a documented Rust packaging/update design is approved.
- Releases consume a verified source revision, dependency lock, feature/module profile, platform matrix, license notices, test evidence and reproducible build inputs; outputs need a capability manifest, checksums/provenance and upgrade/rollback instructions.
- Trust installation, service integration, storage migration and executable replacement are explicit operational actions, not incidental effects of documenting or testing a release. Upgrade/reload compatibility includes persistent data and overlapping resource owners.

**Proposed seams and parallel leaves.** Freeze module descriptor/capability and artifact metadata contracts first. Separate deterministic registry/profile generation; extension developer API/examples; capability/docs/completion generation; platform packages/containers; dependency/license/provenance inventory; reproducibility checks; upgrade/rollback tests with temporary executables and storage. The coordinator owns shared manifests, lockfiles, generated registry and CI/release aggregation. Do not expose a Rust dynamic-library ABI or translate arbitrary Go plugins without an explicit product/architecture decision.

**Acceptance and risks.** Match selected module IDs and capabilities to the pinned inventory; test missing/duplicate IDs, disabled feature errors and consistent `list-modules`/help/build info. Gate artifacts on exact-head integration evidence, platform checks, dependency/license review and local install/upgrade/rollback fixtures. Caddy's standard module set is the initial coverage boundary; third-party plugin/source/ABI compatibility is not promised. Replace or explicitly exclude Go package-build/self-update commands until a Rust policy exists. No production deployment, root-store installation, persistent-service creation or release publication is authorized merely by completing this plan.

[adapters]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/configadapters.go
[warnings]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/warning/warning.go
[cf-adapter]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/adapter.go
[cf-lexer]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/lexer.go
[cf-parser]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/parse.go
[cf-cursor]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/dispenser.go
[cf-importgraph]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/importgraph.go
[cf-importargs]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/importargs.go
[cf-format]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/caddyfile/formatter.go
[cf-http]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/httpcaddyfile/httptype.go
[cf-address]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/httpcaddyfile/addresses.go
[cf-directives]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddyconfig/httpcaddyfile/directives.go
[cli-commands]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/commands.go
[cli-cobra]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/cobra.go
[cli-main]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/main.go
[cli-funcs]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/commandfuncs.go
[cli-storage]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/storagefuncs.go
[cli-signals]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/sigtrap.go
[cli-windows]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/service_windows.go
[cli-notify]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/notify
[logs-core]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/logging.go
[logs-http]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/logging.go
[logs-modules]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/modules/logging
[metrics-core]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/metrics.go
[metrics-http]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/metrics.go
[metrics-proxy]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/reverseproxy/metrics.go
[metrics-handler]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/metrics/metrics.go
[metrics-admin]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/metrics/adminmetrics.go
[event-model]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddy.go#L1105
[events-app]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyevents/app.go
[events-config]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyevents/eventsconfig/caddyfile.go
[trace-module]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/tracing/module.go
[trace-wrapper]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/tracing/tracer.go
[trace-provider]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/caddyhttp/tracing/tracerprovider.go
[test-helper]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddytest/caddytest.go
[adapt-driver]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/caddytest/integration/caddyfile_adapt_test.go
[adapt-corpus]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/caddytest/integration/caddyfile_adapt
[test-integration]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/caddytest/integration
[stock-main]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/caddy/main.go
[stock-imports]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/modules/standard/imports.go
[cli-packages]: https://github.com/caddyserver/caddy/blob/0d98caea58f794f88e709b1bef2880996a471bca/cmd/packagesfuncs.go
[release-workflows]: https://github.com/caddyserver/caddy/tree/0d98caea58f794f88e709b1bef2880996a471bca/.github/workflows
