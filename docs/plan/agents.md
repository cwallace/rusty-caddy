# Agent execution and ownership protocol

This protocol supports a large queue of independent workers without assuming unlimited live agents or compute. The current live tool budget is four agents including the coordinator. Future runners can use more worktrees/workers while retaining the same ownership and verification rules. No implementation work is started by the planning/query tools.

## Roles

| Role | Responsibility | Exclusive coordination writes |
| --- | --- | --- |
| Coordinator/integrator | Priorities, task refinement/leases, provider revisions, workspace/dependency choices, registry aggregation and merge queue | Task/contract/module indices, root manifests/lockfile, shared API/dispatch adapters, generated registry and CI |
| Specification owner | Characterize one subsystem against pinned source and isolated oracle; enumerate exact fields/defaults/errors/lifetime | Assigned behavior dossier and inert discovery corpus |
| Interface owner | Version one shared contract, producer/consumer doubles and migration notes | Assigned API leaf file and versioned contract document; parent exports remain coordinator-owned |
| Implementation owner | One bounded behavior slice on an assigned branch/worktree | Packet source subtree, packet tests/specification, dependency/registry change requests and handoff |
| Independent reviewer | Check implementation against contract/source, risk cases, scope and licensing | Review/evidence artifact; no implementation edits during the review |
| Independent verifier | Run affected and integration/oracle suites at the exact candidate/integrated head | Test reports/artifact hashes and CI/head evidence |

Review and verification may share a reviewer for routine work, but neither may be the implementer. For protocol, crypto, lifecycle and storage changes, prefer a separate reviewer and verifier. Agent count is less important than independent evidence.

## Claim and worktree lifecycle

1. Run `python3 scripts/plan.py check`; select candidates with `ready`/`batch`, read the component dossier and proposed/frozen contracts. **A selection or rendered prompt is not a claim.**
2. A single coordinator grants a lease with task ID, worker identity, exact base commit, branch/worktree, exclusive writes, required interface digests, start/expiry and build/test budget. An automated future coordinator needs transactional compare-and-set claims, not multiple agents overwriting Git JSON.
3. Use one branch and separate worktree per implementation packet. Suggested names: `agent/<task-id>` and a sibling worktree directory outside other workers' source roots. Create worktrees through the host's supported workflow or `git worktree add` only after a lease is granted; never build in another worker's checkout.
4. Check the base tree and read applicable instructions before writing. You are not alone; preserve others' changes. Read access to shared source/oracle is fine; writes are limited to leased paths. Subdelegate only with coordinator-allocated child packets/paths and available slots; do not recursively oversubscribe the pool.
5. Report progress, discovered contract changes, blockers and evidence to the coordinator. While a provider is unfinished, continue independent documentation/corpus/mock-backed implementation if the accepted contract permits it. Contract changes pause dependent integration until the consumers are rebound and revalidated.
6. An expired lease is a recovery signal. Confirm the former worker has stopped, preserve its branch/commits, and explicitly reassign ownership. Expiry never authorizes simultaneous writes.
7. Commit a coherent implementation and submit the handoff plus shared-change requests. Do not change global task status, other packet files, or the public support inventory to declare yourself verified.
8. Reviewer checks the branch; verifier runs its tests; integrator merges/rebases one package onto current main, applies reviewed shared wiring, and runs the relevant real-provider integration gate. Verification evidence must name the integrated head, not only the worker's earlier SHA.

An external state snapshot may be supplied as `python3 scripts/plan.py --state /path/to/coordinator-state.json ready`. It is only an input to read-only validation/querying; the script never updates state, creates worktrees, allocates agents, acquires leases, or runs arbitrary packet commands.

## Readiness, status and integration

Stored task states are `planned`, `claimed`, `in_progress`, `implemented`, `integrated`, `verified`, and `released`. Readiness is computed, not stored. A planned task can be blocked by dependencies/contracts/acceptance without inventing progress. Keep the reason in the coordinator handoff/state report.

- **Specification ready:** source pin and subsystem boundary known; no runtime API required. It may collect future fixtures only in an inert directory.
- **Implementation ready:** specification and `build_dependencies` verified; each required contract accepted at the requested version and exact content digest; coordinator has bound actual executable acceptance commands (`acceptance_bound: true`); lease/worktree/budget assigned.
- **Implemented:** private candidate commit and packet-level tests exist. Approved doubles are allowed, and unresolved real-provider integration remains explicit.
- **Integration eligible:** candidate leaves reach `implemented`; provider integration packages reach their declared verified scope; contract revisions match. `integration_dependencies` make those gates visible without serializing all consumer coding behind provider implementation.
- **Verified:** independently reviewed, merged/integrated head with matching CI head, artifact digests, actual case set and explicit supported profile. A successful mock-only unit suite cannot satisfy this state.
- **Released:** the verified profile is included in a named release/qualification result. Registration/enabled/implemented/verified/released are different facts.

The checked-in backlog intentionally starts with unbound implementation acceptance and proposed contract hashes. Specification owners must refine broad leaves and produce real test targets; the coordinator binds them before dispatch. A command such as `python3 scripts/plan.py check` is an index check, not sufficient runtime acceptance.

## Shared-file policy

The coordinator owns the root `Cargo.toml`, `Cargo.lock`, `.github/workflows/`, existing core/HTTP/CLI dispatch seams, parent module exports and generated registries. The reserved paths are listed in `planning/work-packages.json`. Workers may edit a `mod.rs` inside their own exclusive subtree, never the parent's wiring by implication.

Dependency/API/registry requests go under `planning/requests/<TASK-ID>/`. A request states the exact crate/features/version or module ID/config schema, why it is needed, license/unsafe/resource implications, consumer contract revision and proposed integration patch. The integrator batches compatible changes; workers continue on approved doubles or independent fixtures while wiring serializes.

Future modules contribute descriptors in packet-owned paths. One aggregator deterministically checks duplicate IDs, namespace/capability types and enabled feature selection. A list of known IDs must not cause unsupported handlers to silently load. The initial closed enum/config model is replaced only by the foundation integration owner with existing oracle cases retained.

Global planning JSON is coordinator-owned. Workers report through their own `planning/handoffs/<TASK-ID>.json`, not a shared append log. This avoids status merge conflicts and accidental lease theft. The central claim service/single writer remains the authority across worktrees.

## Resource and fixture isolation

- Share the pinned Caddy binary/source snapshot read-only. Every test process uses fresh temp data/config roots, ephemeral listener/origin ports and owned cleanup. Never attach tests to an existing user's Caddy/admin instance.
- Each worktree gets separate Cargo target/test scratch directories. A coordinator can share a read-only/prepared dependency cache safely, but must not have unrelated Cargo jobs contending on the same build target tree.
- Dispatch documentation/corpus work broadly. Gate compiler, fuzz, CA/DNS fixtures, load and CI jobs with explicit CPU/memory/port budgets. Do not run a load benchmark while other workers compile on the same measurement host.
- Use local DNS/HTTP/FastCGI/TLS/ACME fixtures and fake clocks. Keep public issuance, live trust-store modification, deployment and other external effects outside fixture execution. Existing task authorization and user instructions remain authoritative; this protocol creates no additional approval ceremony.
- No silent skips or percentage claims. A custom plugin build must identify its module set/build provenance; stock-binary evidence must not be used to claim compatibility for custom providers.

## First practical dispatch

For the present four-slot environment: coordinator plus three specification agents. Prioritize core/module lifecycle, HTTP/body/response semantics, and adapter/verification discovery, then rotate the remaining subsystem specifications. `BOOT` can proceed while those dossiers mature. For a larger pool, `batch --kind specification --slots N` selects disjoint documentation packets; implementation batches widen as individual contracts and the feature activator merge.

Keep one integration lane by default. Additional integrators are possible only with distinct frozen integration branches/ownership and a single final merge queue; do not treat independent worktrees as protection from incompatible interfaces or merged-tree failures.
