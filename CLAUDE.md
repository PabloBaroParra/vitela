# Vitela

PDF editor: Rust core in `core/` (workspace crates `pdf-*`), platform shells in `apps/`.
Core gate: `cargo fmt --all -- --check`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`.
A shell only type-checks on its own platform; say which gates you could not run.
Never push to or merge into `main`; work arrives by pull request and the maintainer merges.
