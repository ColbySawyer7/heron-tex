use crate::error::{Error, Result};
use crate::model::PrettyDocument;
use crate::model::PrettySource;
use crate::parse::parse_pretty_document;
use crate::scan::normalize_path;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub trait ProjectStore {
    fn list_paths(&self) -> Result<Vec<String>>;
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>>;

    fn read_text(&self, path: &str) -> Result<String> {
        Ok(String::from_utf8(self.read_bytes(path)?)?)
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        self.files
            .insert(normalize_path(&path.into()), bytes.into());
    }

    pub fn from_sources(files: &[PrettySource]) -> Self {
        let mut store = Self::new();
        for file in files {
            store.insert(file.path.clone(), file.content.clone().into_bytes());
        }
        store
    }
}

impl ProjectStore for MemoryStore {
    fn list_paths(&self) -> Result<Vec<String>> {
        Ok(self.files.keys().cloned().collect())
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        self.files
            .get(&normalize_path(path))
            .cloned()
            .ok_or_else(|| Error::MissingFile(path.to_string()))
    }
}

#[derive(Clone, Debug)]
pub struct FsStore {
    root: PathBuf,
}

impl FsStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl ProjectStore for FsStore {
    fn list_paths(&self) -> Result<Vec<String>> {
        let mut paths = Vec::new();
        collect_files(&self.root, &self.root, &mut paths)?;
        paths.sort();
        Ok(paths)
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let full = self.root.join(normalize_path(path));
        if !full.starts_with(&self.root) {
            return Err(Error::Message("path escapes project root".into()));
        }
        Ok(fs::read(full)?)
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out)?;
        } else if path.is_file() {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            out.push(normalize_path(&rel.to_string_lossy()));
        }
    }
    Ok(())
}

pub fn load_project(store: &dyn ProjectStore) -> Result<(Vec<PrettySource>, Vec<String>)> {
    let paths = store.list_paths()?;
    let mut files = Vec::new();
    let mut assets = Vec::new();
    for path in paths {
        if is_text_source(&path) {
            files.push(PrettySource {
                path: path.clone(),
                content: store.read_text(&path)?,
            });
        } else {
            assets.push(path);
        }
    }
    Ok((files, assets))
}

pub fn compile_store(store: &dyn ProjectStore, entrypoint: &str) -> Result<PrettyDocument> {
    let (files, assets) = load_project(store)?;
    if files.is_empty() {
        return Err(Error::Message("project has no TeX source files".into()));
    }
    Ok(parse_pretty_document(entrypoint, &files, &assets))
}

pub fn is_text_source(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".tex")
        || lower.ends_with(".ltx")
        || lower.ends_with(".sty")
        || lower.ends_with(".cls")
        || lower.ends_with(".bbl")
        || lower.ends_with(".bib")
        || lower.ends_with(".txt")
}
