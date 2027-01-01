# heron-tex

[![CI](https://github.com/ColbySawyer7/heron-tex/actions/workflows/ci.yml/badge.svg)](https://github.com/ColbySawyer7/heron-tex/actions/workflows/ci.yml)
[![Release](https://github.com/ColbySawyer7/heron-tex/actions/workflows/release.yml/badge.svg)](https://github.com/ColbySawyer7/heron-tex/actions/workflows/release.yml)

Apache-2.0 licensed TeX compiler that turns a manuscript into a readable structured draft. S3-compatible storage is a first-class project source, including Amazon S3 and Cloudflare R2.

The compiled PDF remains the typeset record. This crate drafts the paper: macros, includes, math, figures, tables, citations, and bibliographies become a document model you can render on the web.

## Install

Copy and run:

```bash
cargo install --git https://github.com/ColbySawyer7/heron-tex --locked
```

Add it to a Rust project:

```bash
cargo add --git https://github.com/ColbySawyer7/heron-tex heron-tex
```

## Use the CLI

```bash
heron-tex compile main.tex --dir ./paper
```

Compile from S3 with the usual AWS credentials:

```bash
heron-tex s3 main.tex --uri s3://papers/attention
```

Compile from Cloudflare R2. Region defaults to `auto`:

```bash
export AWS_ACCESS_KEY_ID=...
export AWS_SECRET_ACCESS_KEY=...
heron-tex s3 main.tex --uri s3://papers/attention --r2-account "$R2_ACCOUNT_ID"
```

## Use the library

```rust
use heron_tex::{parse_pretty_document, PrettySource};

let doc = parse_pretty_document(
    "main.tex",
    &[PrettySource { path: "main.tex".into(), content: source }],
    &[],
);
```

Read a project from R2:

```rust
use heron_tex::{compile_s3, S3Project};

let project = S3Project::from_uri("s3://papers/attention/")?
    .with_r2_account("<accountid>");
let doc = compile_s3(&project, "main.tex").await?;
```

Credentials come from `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`, or from `S3Project` fields. `AWS_ENDPOINT_URL`, `R2_ENDPOINT`, and `R2_ACCOUNT_ID` are enough to point the compiler at a custom store. Custom endpoints default the region to `auto`.

## WASM

```bash
wasm-pack build --release --target web -- --no-default-features --features wasm
```

`parse_pretty_document_json` returns the same draft document the native compiler emits.

## CI and releases

GitHub Actions runs format, Clippy, tests, MSRV, and the WASM build on every push and pull request. Tag `vX.Y.Z` to cut a GitHub Release with CLI binaries and the WASM package. Set the `CARGO_REGISTRY_TOKEN` repository secret to publish that tag to crates.io.

## Contributing

Pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup, tests, and review. [@ColbySawyer7](https://github.com/ColbySawyer7) is the only pull request reviewer for now. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security issues through [SECURITY.md](SECURITY.md).

## License

Apache License 2.0. See [LICENSE](LICENSE).
