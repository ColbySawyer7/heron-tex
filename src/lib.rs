//! heron-tex compiles TeX manuscripts into a structured draft.
//!
//! S3-compatible storage is a first-class project source: point the compiler at a
//! bucket prefix, including Cloudflare R2, and draft the paper from those objects.

#![forbid(unsafe_code)]

mod error;
mod model;
mod parse;
mod scan;
mod store;

#[cfg(feature = "s3")]
mod s3;

#[cfg(feature = "wasm")]
mod wasm;

pub use error::{Error, Result};
pub use model::{
    block_plain_text, flatten_inlines, BibEntry, BlockKind, GraphicKind, InlineStyle, OutlineItem, PrettyBlock,
    PrettyDocument, PrettyFootnote, PrettyGraphic, PrettyInline, PrettySource,
};
pub use parse::{detect_columns, parse_pretty_document, resolve_graphic_path};
pub use store::{compile_store, load_project, FsStore, MemoryStore, ProjectStore};

#[cfg(feature = "s3")]
pub use s3::{compile_s3, S3Project, S3Store};

pub fn compile(entrypoint: &str, files: &[PrettySource], assets: &[String]) -> PrettyDocument {
    parse_pretty_document(entrypoint, files, assets)
}
