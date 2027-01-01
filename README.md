# heron-tex

Apache-2.0 licensed TeX compiler that turns a manuscript into a readable structured draft. S3-compatible storage is a first-class project source, including Amazon S3 and Cloudflare R2.

The compiled PDF remains the typeset record. This crate drafts the paper: macros, includes, math, figures, tables, citations, and bibliographies become a document model you can render on the web.

## Install

```bash
cargo add heron-tex
cargo install heron-tex
```

## Compile from files

```rust
use heron_tex::{parse_pretty_document, PrettySource};

let doc = parse_pretty_document(
    "main.tex",
    &[PrettySource { path: "main.tex".into(), content: source }],
    &[],
);
```

## Compile from S3

```rust
use heron_tex::{compile_s3, S3Project};

let project = S3Project::from_uri("s3://papers/attention/")?
    .with_endpoint("https://<accountid>.r2.cloudflarestorage.com")
    .with_region("auto");
let doc = compile_s3(&project, "main.tex").await?;
```

Credentials come from the standard AWS environment variables, or from `S3Project` fields. Custom endpoints cover R2, MinIO, and other S3-compatible stores.

```bash
heron-tex compile main.tex --dir ./paper
heron-tex s3 main.tex --uri s3://papers/attention --endpoint "$R2_ENDPOINT"
```

## WASM

```bash
wasm-pack build --release --target web -- --no-default-features --features wasm
```

`parse_pretty_document_json` returns the same draft document the native compiler emits.

## License

Apache License 2.0. See [LICENSE](LICENSE).
