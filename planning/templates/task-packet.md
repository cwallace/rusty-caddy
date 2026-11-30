# Task packet

Copy this into a coordinator-issued assignment; replace every placeholder before dispatch. The read-only `scripts/plan.py prompt TASK-ID` command can prefill the checked-in fields but does not claim the work.

- Task/component/kind:
- Worker and coordinator identities:
- Lease ID, issued time, expiry/recovery policy:
- Exact base commit, branch and worktree:
- Pinned upstream commit and source/tests to read:
- Component dossier and field-level specification:
- Accepted contract IDs, versions, file digests and provider commits:
- Build prerequisites versus real-provider integration prerequisites:
- Exclusive write scopes and read-only shared files:
- Budget: agent slots, concurrent builds, CPU/memory, fixture ports/temp roots and CI use:
- Bounded behavior/outcome:
- Deliberate exclusions and current unsupported behavior:
- Observable valid/invalid/edge/platform/resource cases:
- Exact unit/property/fuzz commands:
- Exact oracle profile/case commands and expected observations:
- Cross-feature/lifecycle integration checks:
- Dependency/registry/API requests to coordinator:
- Required artifacts and independent reviewer/verifier:

You are not alone in the codebase. Preserve others' work; do not edit parent manifests/locks/dispatch or generated aggregates unless the lease explicitly assigns coordinator ownership. Keep discovery fixtures inert. An approved double permits coding but not a compatibility claim. If an interface changes, report the affected consumers and continue only independent authorized work.

## Handoff

Record task ID, actual implementation commit/base, changed paths, contracts consumed, each check/command/result, evidence paths/hashes, remaining doubles/gaps, dependency requests, and proposed integration order. A coordinator updates the global indices after independent review; the worker does not self-promote to verified.
