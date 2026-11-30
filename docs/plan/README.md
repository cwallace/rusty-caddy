# Caddy-to-Rust implementation program

This is the entry point for the full port. It preserves the existing working preview while dividing the remaining work into independently owned, testable packages. **The plan is not an implementation claim.** The baseline is commit `72affeba3c10eec3e6dfef9ac577e541ea6762bb`, with 29 Rust tests, 112 HTTP comparisons, and 29 socket scenarios in its [successful CI run](https://github.com/cwallace/rusty-caddy/actions/runs/46373126520).

The reference stays Caddy **v2.11.9**, commit `0d98caea58f794f88e709b1bef2880996a471bca`. It must not silently track upstream main.

## Read in this order

1. [Architecture and subsystem index](../architecture/README.md): 28 components and the configuration/request/certificate flows.
2. The component's filled dossier in [core/security](../architecture/core-and-security.md), [HTTP/proxy](../architecture/http-and-proxy.md), or [configuration/operations](../architecture/config-and-operations.md).
3. [Execution phases and dependency gates](execution.md), then [agent coordination](agents.md).
4. [Proposed interface contracts](../contracts/proposals.md). These are design inputs; none is frozen or implemented by this planning change.
5. The machine-readable [work packages](../../planning/work-packages.json), [components](../../planning/components.json), [contract registry](../../planning/contracts.json), and [stock module inventory](../../planning/upstream-modules.json).
6. [Parity and verification requirements](verification.md), the [task packet template](../../planning/templates/task-packet.md), and [behavior specification template](../../planning/templates/behavior-spec.md).

## Scope and completion

The initial product target is the **stock Caddy distribution**: all **136 IDs** reported by the pinned official binary, the non-module core/control/configuration/platform facilities, and the required behavior supplied by external libraries. The inventory maps each stock ID to an owning component, exact source file/line, source digest, registry kind, and current Rust coverage. It includes the Caddyfile adapter, which uses a separate adapter registry. The source-only dummy client verifier is recorded separately and is not counted as a stock module.

Community plugins, arbitrary Go source/plugin compatibility, xcaddy/Go-package build operations, and every third-party DNS/provider integration are separate product decisions. Each must be classified explicitly rather than disappearing from a completion calculation. Go's HTTP/TLS runtime, CertMagic, acmez, Smallstep, CEL, URLPattern, templates/Sprig, compression libraries, quic-go, and telemetry integrations are external behavior dependencies, not code already implemented by porting this repository.

There are **170 initial work packages**: 28 detailed specifications, one coordination/scaffolding package, eight interface packages, 98 implementation leaves, 28 component integrations, one `SEAM-TLS-STATIC` bootstrap integration, and six cross-component qualification gates. They are a planning backlog, not estimates of equal effort. A specification owner must split a leaf further if it cannot fit one bounded change/review. The current implementation remains a partial HTTP/1/static-response preview.

Every component follows: **characterize → specify → freeze the required seams → implement → integrate real providers → independently verify → release a declared support profile**. Pure Caddyfile adaptation may progress ahead of runtime support for its output. Unit tests against doubles permit implementation progress but do not establish integrated Caddy compatibility.

`SEAM-TLS-STATIC` verifies the limited static-certificate backend needed to integrate listeners, HTTP and local PKI. Full TLS and managed proxy transports have later integration gates; the bootstrap does not establish their complete support. The [execution graph](execution.md#phase-3--real-provider-component-integration) preserves this distinction without a TLS/HTTP dependency cycle.

## Immediate launch sequence

```sh
python3 scripts/plan.py check
python3 scripts/plan.py ready --kind specification
python3 scripts/plan.py batch --kind specification --slots 3
python3 scripts/plan.py prompt SPEC-http-engine
```

At publication, 28 component specification packages and the coordinator's `BOOT` package have no unmet dependencies. Implementation leaves are deliberately blocked: no proposed interface has been approved, hashed, and published. Before dispatch, the coordinator must acquire a real exclusive lease and record base commit/owner/worktree; the read-only query tool does not reserve work.

Use all available agent capacity for independent discovery, contracts, corpus capture, and approved leaf implementations. The current live environment has four agent slots including the coordinator; this repository's queue is designed to work with larger future pools. More simultaneous builds, conflicting edits, or unverified mocks do not increase reliable throughput.

## Definition of a complete port

The stock target is complete only when its in-scope behavior passes the relevant gates. Earlier releases may declare smaller support profiles with explicit deferrals; those deferrals remain unfinished work for the full port.

- Every stock module and non-module subsystem is either verified in a named support profile or visibly deferred with a reason and tracking package.
- Accepted configuration fields, defaults, errors, CLI behavior, adapter output, security policies, protocol interactions, resource lifetime, persistence, and platform differences have evidence.
- Failed reloads, overlapping generations, streaming cancellation, issuance/storage failure, and cross-feature order have been tested with real providers.
- Release artifacts, provenance/licenses, long-run resource behavior, operational recovery, and rollback satisfy the qualification gate.
- A test count, module registration count, mock-only implementation, or low-load benchmark is never used as a global compatibility percentage.
