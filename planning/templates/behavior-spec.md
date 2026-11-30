# Subsystem behavior specification

## Identity and scope

Component/task, pinned upstream commit/module IDs/commands, exact source symbols and upstream tests. Mark current Rust coverage and explicit exclusions.

## Inputs and outputs

Enumerate fields/options, types, required/default/omitted/null/zero/negative cases, ordering, placeholder/environment timing, validation, warnings/errors/status/exit/schema and stable-versus-volatile output. Include valid and failing examples with provenance.

## Execution and ownership

Describe construction/provision/validate/start/request-or-operation/stop/cleanup. Identify side effects and failure at each transition; original versus mutable state; generation overlap and persistent/shared resources. Name socket/task/body/buffer/file/lock/cache/key ownership, cancellation, backpressure, hard bounds and time/clock semantics.

## Dependencies and Rust design

Separate upstream Go packages from actual behavior dependencies, third-party libraries and runtime facilities. List accepted/proposed interfaces and decision records. State what may be implemented against doubles and which real providers must be integrated before parity. Define exclusive leaf files and coordinator-owned wiring.

## Test matrix

| Case ID | Upstream source/test | Input/environment | Expected observation | Failure/resource/platform dimension | Oracle/profile/command | Activation status |
| --- | --- | --- | --- | --- | --- | --- |

Include composition/order, disconnect/cancellation, reload, persistence, concurrency and malformed input where relevant. Distinguish semantic JSON goldens, byte comparisons, socket/timing checks and language conformance. A missing Rust feature is a recorded gap, not a passing/skipped test.

## Evidence and open decisions

Actual commands/results, captures/hashes, reviewed provider/contract versions and integrated head. List unverified assumptions, unsafe/crypto/license dependencies, alternate backend tradeoffs and further packet splits. Do not claim complete/verified status from this document alone.
