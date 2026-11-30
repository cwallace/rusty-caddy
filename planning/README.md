# Machine-readable planning records

`components.json` is the subsystem index. `upstream-modules.json` maps the stock oracle's 136 IDs to exact source/owner/implementation packages and current support. `upstream-dependencies.json` records all 167 requirements in pinned `go.mod`; it is a triage inventory, not a resolved binary SBOM or a Rust dependency choice. `contracts.json` holds the versioned interface definitions. `work-packages.json` defines the execution DAG and exclusive ownership; **all 170 packages are planned, not already performed**.

Read [the implementation program](../docs/plan/README.md) before dispatching work. Fields are intentionally explicit so a fresh agent does not need chat history.

## Query and validation

```sh
python3 scripts/plan.py check
python3 scripts/plan.py ready --kind specification
python3 scripts/plan.py ready --kind implementation --json
python3 scripts/plan.py batch --kind specification --slots 3
python3 scripts/plan.py show IMPL-proxy-core-retry
python3 scripts/plan.py prompt SPEC-http-engine
```

Checks reject missing/duplicate IDs, broken component/contract anchors, pin mismatches, cycles, concurrent write overlaps, reserved-path ownership, unowned modules, invalid source locations/digests and unsupported verification evidence. The dependency inventory must match its schema, upstream pin, requirement count and unique module names; `check --source <pinned-source-root>` also verifies its `go.mod` digest and exact module/version/indirect line anchors, alongside module anchors/digests and component source paths.

The query tool is read-only. `batch` is a conflict-free suggestion at one metadata snapshot, **not a lease**. The coordinator is the single claim/status writer; a future multi-coordinator service must use atomic compare-and-set leases. State snapshots may override task status/owner/base/lease/evidence and approved acceptance/contract bindings, not write scopes, dependencies or `required_contracts`. A `contract_refs` override must preserve every required ID/version exactly; it may bind the content digests, not erase or substitute contracts:

```json
{
  "tasks": {
    "SPEC-http-engine": {
      "status": "claimed",
      "owner": "worker-identity",
      "base_commit": "the actual 40-character base SHA",
      "lease_expires_at": "the actual UTC expiry"
    }
  }
}
```

The values above describe the format; they are not an active state snapshot. Use `python3 scripts/plan.py --state /path/to/coordinator-state.json ready` to inspect a real snapshot. Every non-planned task needs an owner and exact 40-character hexadecimal `base_commit`; claimed/in-progress tasks also need a timezone-aware UTC `lease_expires_at`, such as an actual expiry ending in `Z` or `+00:00`. Expired leases remain owned until the coordinator confirms recovery; the tool never steals them.

Prerequisites are enforced for active and completed tasks as well as for readiness queries. An overlay cannot advance a status while its build dependencies, minimum integration states, accepted contract digests or concrete acceptance binding remain unsatisfied. `prompt` rejects blocked packets, while `show` explains their blockers. Checking a snapshot does not acquire a lease, run its acceptance commands or verify an external CI result.

## Work-package schema, version 1

- `id`, `component`, `title`, `kind`, `priority`, `resource_class`, `execution_role`: stable identity/routing; lower priority number schedules earlier. Kinds are specification, coordination, contract, implementation, integration and qualification.
- `upstream_commit`, `upstream_paths`: immutable reference, independently of proposed Rust directory ownership.
- `status`, `owner`, `base_commit`, `lease_expires_at`: work state and coordinator lease; readiness is computed. Non-planned states require an owner and exact base SHA. Claimed/in-progress states require a UTC lease expiry. `implemented` and later require a real implementation SHA and bound acceptance; verified/released require integrated-head CI and independent report evidence.
- `build_dependencies`: must be verified before this packet builds/starts.
- `integration_dependencies`: `{id, minimum_state}` edges; candidate leaves may be implemented, real-provider gates must be verified. These edges are used for integration dispatch without blocking independent consumer coding.
- `required_contracts`, `contract_refs`: immutable required IDs and corresponding versions/exact content digests. Their sets must match, with no duplicate reference IDs. State overlays preserve required IDs/versions. Proposals and null digests cannot satisfy readiness. Accepted contract digests include every sorted file's path plus NUL, contents plus NUL, hashed with SHA-256; provider commit and verified owner package are required.
- `write_scopes`: canonical root-relative literal files or directory prefixes ending `/`, plus a packet-owned handoff. No globs, absolute paths, `..` or aliases such as `./path`. Ancestor-dependent tasks may reuse a path sequentially; incomparable DAG tasks must have disjoint scopes. Root integration/manifest paths remain reserved for coordinator ownership.
- `deliverables`, `validation_commands`, `acceptance_bound`: bounded behavioral expectations and actual tests. Implementation acceptance remains unbound until its specification/commands are independently reviewed; an index check alone cannot verify runtime behavior.
- `evidence`: implementation and integrated commits, matching `ci_commit`, actual CI URL, independent reviewer/verifier and `{path, sha256}` report artifacts. The validator checks structure/digests, not whether the claimed CI job actually passed.

Proposed directories and validation commands referring to future packages do not imply those packages exist. `BOOT` and contract owners establish them; the coordinator refines/binds commands before dispatch. Workers propose changes in `planning/requests/<TASK-ID>/` and report in `planning/handoffs/<TASK-ID>.json`; they do not edit the global index.

## Verified support profiles

Module registration and implementation ownership do not establish supported behavior. A module with `rust_support: verified` must have a verified/released real `integration_gate` and nonempty `verified_profiles` claims. The initial profile registry is empty; this plan publishes no new verified runtime support.

Every module's integration gate must consume all its declared implementation owners through the dependency graph; an unrelated gate in the same component cannot establish its integration.

The version-1 evidence schema uses these records in `upstream-modules.json` and referenced JSON artifacts:

- `support_profiles[]`: `{id, gate, integrated_commit, case_manifest: {path, sha256}, verification_report: {path, sha256}}`. The gate must be a verified/released integration or qualification task, either the module's integration gate or a downstream gate that depends on it.
- Each module's `verified_profiles[]`: `{id, cases: [case_id, ...]}`. The ID resolves to the profile registry; claimed case IDs must be nonempty and name that module in the manifest.
- Case manifest: `{upstream_commit, cases: [{id, modules: [module_id, ...], input: {path, sha256}, expected: {path, sha256}}]}`. Case IDs are unique, and each claimed input/expected artifact must exist with the recorded SHA-256.
- Verification report: `{upstream_commit, integrated_commit, ci_url, passed_cases: [case_id, ...]}`. Every claimed case must be reported as passed. The manifest and report must use the pinned upstream commit.

Both profile artifact references are canonical repository-relative `{path, sha256}` records checked against actual files; resolved symlinks must remain inside the repository. The verification-report reference must also appear in the gate's `evidence.reports`. Profile and report integrated commits must match the gate's integrated head; the report's CI URL must match the gate's CI URL, and the gate's `ci_commit` must equal that head. These checks bind claims to exact artifacts and one integration result. Independent review and CI/oracle execution establish whether those recorded results demonstrate the claimed behavior.

## Rebuild the source inventory

Use a read-only source snapshot and checksum-verified binary matching `upstream.json`:

```sh
python3 scripts/inventory_caddy.py --source /path/to/caddy-source --caddy /path/to/caddy-v2.11.9 --output /tmp/upstream-modules.json --dependencies-output /tmp/upstream-dependencies.json
python3 scripts/plan.py check --source /path/to/caddy-source
```

Review changes before replacing checked-in records. The generator compares the binary's module list to unique literal source registrations and separately resolves the HTTP Caddyfile adapter registration. A custom build or new upstream release needs a separately reviewed profile, pin, digest and scope; it must not silently overwrite stock compatibility claims.
