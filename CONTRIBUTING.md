# Contributing to heron-tex

Thanks for helping improve heron-tex. This crate drafts readable papers from TeX, including projects stored on disk or in S3-compatible storage such as Cloudflare R2.

By contributing, you agree that your work is licensed under Apache-2.0, and you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Maintainer

[@ColbySawyer7](https://github.com/ColbySawyer7) is the only pull request reviewer for now. Every change lands through a pull request, and that review is required before merge.

## Before you start

1. Search [existing issues](https://github.com/ColbySawyer7/heron-tex/issues) so the work is not already underway.
2. Open an issue for bugs, TeX coverage gaps, or larger design changes before sending a large pull request.
3. Keep pull requests focused. One fix or feature is easier to review than a mixed batch.

## Development

You need Rust 1.88 or newer.

```bash
git clone https://github.com/ColbySawyer7/heron-tex.git
cd heron-tex
cargo test --locked --all-features
```

Useful checks, the same ones CI runs:

```bash
cargo fmt --all
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo clippy --locked --all-targets --no-default-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
cargo build --locked --examples
```

WASM:

```bash
rustup target add wasm32-unknown-unknown
wasm-pack build --release --target web -- --locked --no-default-features --features wasm
```

The crate forbids `unsafe` code.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Make the change, including tests when behavior changes.
3. Run the checks above.
4. Open a pull request against `main`.
5. Fill in the pull request template.
6. Wait for CI and for review from @ColbySawyer7.

`main` is protected. Force pushes and branch deletion are blocked. Merges require:

- a pull request
- passing `Check`, `MSRV 1.88`, and `WASM` status checks
- review from @ColbySawyer7

## What to include

- A short summary of the problem and the change
- Tests for parser, CLI, S3/R2, or WASM behavior you touched
- README updates when the public CLI or library API changes

Do not commit secrets, bucket credentials, or private manuscripts.

## Reporting bugs

Use the bug report template and include:

- the TeX or command that failed
- expected vs actual draft output
- whether the source was a local directory, S3, or R2

## Security

Do not open a public issue for a vulnerability. Use [private vulnerability reporting](https://github.com/ColbySawyer7/heron-tex/security/advisories/new) instead. See [SECURITY.md](SECURITY.md).
