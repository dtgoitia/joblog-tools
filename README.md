# joblog-tools

A CLI for working with Markdown.

## Development

The CLI is a single Rust binary, `joblog-tools`, defined in `src/main.rs`. It can be built in two ways.

### With Nix (reproducible, sandboxed)

```sh
nix build          # binary ends up at ./result/bin/joblog-tools
nix run            # build and run in one step (add -- <args> to pass arguments)
```

### With Cargo inside the dev shell (faster for iteration)

```sh
nix develop        # or let direnv load it through .envrc
cargo build                  # → target/debug/joblog-tools
cargo build --release        # → target/release/joblog-tools
cargo run -- <args>
```

The dev shell provides the Rust toolchain pinned in `rust-toolchain.toml`, along with cargo-watch, cargo-nextest and cargo-edit.

> **Note:** `nix build` only includes `Cargo.toml`, `Cargo.lock` and `src/`, and as a flake build it only sees files tracked by git. Run `git add` on new source files before building with Nix. `cargo build` has no such restriction.

### Running tests

Run these from the dev shell:

```sh
cargo test                   # all tests: unit tests in src/ and integration tests in tests/
cargo nextest run            # same, with nextest's faster parallel runner
```

To run a subset:

```sh
cargo test --test mv         # only the integration tests in tests/mv.rs
cargo test <name>            # only tests whose name contains <name>
cargo watch -x test          # re-run the tests on every file change
```

Integration tests live in `tests/`. They run the compiled `joblog-tools` binary against fixture files in `tests/fixtures/`, each copied to a temporary directory first.

> **Note:** `nix build` and `nix flake check` do not run the integration tests, because `tests/` is not part of the Nix build source. Use `cargo test` or `cargo nextest run`.
