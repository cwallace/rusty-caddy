# Contributing

Read [the migration strategy](docs/migration-strategy.md) and [compatibility contract](docs/compatibility.md) before extending behavior. Each increment needs an explicit contract tied to the pinned upstream revision, focused tests, differential fixtures where practical, and updated limitations.

Use `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked`. Build docs with `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`. Run the compatibility harness when HTTP/config behavior changes, and `cargo audit` when dependencies change.

All workspace crates inherit their lint configuration and forbid unsafe code. Keep configuration validation ahead of side effects. Avoid request-path parsing, unbounded buffers/tasks, and panics for external input. Define cancellation and resource ownership when adding asynchronous work.

Do not silently ignore unsupported configuration. Preserve Apache attribution when porting upstream source/tests. Add a notice identifying rewritten or modified upstream material in the relevant file and update NOTICE when appropriate. Document dependencies and explain any performance claims with reproducible measurements.
