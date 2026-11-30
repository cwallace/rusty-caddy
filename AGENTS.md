# Agent guide for Rusty Caddy

This is an independent, incremental Rust reimplementation of pinned Caddy v2.11.9. The current runtime is a partial HTTP/1/static-response preview. Follow the user's active instructions and existing authorization; this guide adds no confirmation or approval ceremony.

## Start here

Read `docs/plan/README.md`, `docs/plan/agents.md`, the assigned component dossier, and `planning/README.md`. Run `python3 scripts/plan.py check`. Source truth is `upstream.json`, the pinned module/dependency inventories and the scoped compatibility contract; do not assume current Caddy main or a similarly named Rust library is equivalent.

The coordinator should delegate independent specification and approved implementation packets concurrently within available agent/build capacity. Use the plan's ready/batch/prompt queries. A query is not a lease: the coordinator assigns task/owner/base/worktree/write paths/contracts/budget. You are not alone; do not revert others' changes or edit another packet's files. Subagents need explicitly allocated child scopes and slots.

## Ownership and interfaces

- One worktree/branch/owner per implementation packet. Shared oracle/source snapshots are read-only; tests own their temporary roots/processes/ports.
- Only the coordinator edits root workspace/lockfile, shared dispatch/API aggregation, generated registries, CI and global task/contract/support indices, unless the assignment explicitly grants that integration responsibility.
- Workers own their packet subtree, tests/specification, handoff and shared-change requests. Parent `mod.rs`/registry wiring is not implicitly part of a leaf directory lease.
- Consume accepted contract versions and exact file digests. All contracts in this initial plan are proposed; implementation tasks are intentionally blocked until concrete tests and contracts are bound. Report changes rather than inventing a private incompatible interface.
- An expired lease is not available work until recovery confirms the former worker stopped. The planning script does not acquire claims or manage agents.

## Preserve behavior

Characterize source/defaults/errors/lifetimes first. Retain attribution when adapting source/tests. Keep strict unsupported-feature rejection and existing oracle cases green. Do not silently discard security/behavior fields, substitute incompatible CEL/URLPattern/Go-template semantics, or claim Go plugin ABI support.

Current upload predraining and idle-on-flush behavior are specialized for static responses. General handlers must integrate the planned fallible middleware/body/response lifecycle before taking uploads or streaming responses. Generation-scoped task/cancellation/cleanup and shared resource leases must be explicit; do not defer them until every plugin is written. No new HTTP parser or cryptography should be invented for this port.

New not-yet-supported cases belong in inert `tests/upstream-corpus/<component>/<packet>/`, never today's automatically activated `tests/compatibility/*.json`. Feature activation and registry changes belong to the coordinator/assigned foundation packet. Clearly distinguish stock and custom oracle builds, adapter output and runtime support, implementation with doubles and real-provider parity.

## Validation and completion

Run focused checks appropriate to changed behavior, then required integration/oracle checks at the actual integrated head. Existing commands are in `README.md`; planning/tool changes use `python3 scripts/plan.py check` and `python3 -m unittest discover -s tests/planning -v`. Workspace crates inherit `unsafe_code = "forbid"`. Dependency/API changes go through the coordinator and appropriate audit/tests.

Use local controlled origins/DNS/CA, injected clocks, bounded buffers/tasks, owned process cleanup and independent-process storage tests. Keep tests isolated from existing services, public issuance and system trust-store changes. Observe the task's actual external-effect authorization.

Report actual commits, changed paths, commands/results, artifacts/digests, unsupported behavior and remaining doubles. Independent review and matching-head CI/oracle evidence are required for verified status; the implementer does not self-promote. Documentation tasks and this plan do not claim new runtime capabilities. Do not use registration counts, test counts or a low-load benchmark as a global compatibility percentage.
