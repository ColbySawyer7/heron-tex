use crate::error::{Error, Result};
use crate::model::PrettyDocument;
use crate::scan::normalize_path;
use crate::store::{compile_store, ProjectStore};
use futures::TryStreamExt;
use object_store::aws::AmazonS3Builder;
use object_store::path::Path as ObjectPath;
use object_store::ObjectStore;
use std::sync::Arc;

/// First-class S3 / R2 / S3-compatible project location.
#[derive(Clone, Debug, Default)]
pub struct S3Project {
    pub bucket: String,
    pub prefix: String,
    pub region: Option<String>,
    pub endpoint: Option<String>,
    pub access_key_id: Option<String>,
    pub secret_access_key: Option<String>,
    pub session_token: Option<String>,
    pub allow_http: bool,
}

impl S3Project {
    pub fn new(bucket: impl Into<String>, prefix: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            prefix: prefix.into(),
            ..Self::default()
        }
    }

    /// Parse `s3://bucket/prefix` or `s3://bucket`.
    pub fn from_uri(uri: &str) -> Result<Self> {
        let rest = uri.strip_prefix("s3://").ok_or_else(|| Error::Message("S3 URI must start with s3://".into()))?;
        let (bucket, prefix) = rest.split_once('/').unwrap_or((rest, ""));
        if bucket.is_empty() {
            return Err(Error::Message("S3 URI is missing a bucket".into()));
        }
        Ok(Self::new(bucket, prefix))
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    pub async fn compile(&self, entrypoint: &str) -> Result<PrettyDocument> {
        let store = self.open().await?;
        compile_store(&store, entrypoint)
    }

    pub async fn open(&self) -> Result<S3Store> {
        let mut builder = AmazonS3Builder::from_env().with_bucket_name(&self.bucket);
        if let Some(region) = &self.region {
            builder = builder.with_region(region);
        }
        if let Some(endpoint) = &self.endpoint {
            builder = builder.with_endpoint(endpoint);
        }
        if let Some(key) = &self.access_key_id {
            builder = builder.with_access_key_id(key);
        }
        if let Some(secret) = &self.secret_access_key {
            builder = builder.with_secret_access_key(secret);
        }
        if let Some(token) = &self.session_token {
            builder = builder.with_token(token);
        }
        if self.allow_http {
            builder = builder.with_allow_http(true);
        }
        if self.endpoint.as_deref().is_some_and(|value| value.contains("r2.cloudflarestorage.com")) && self.region.is_none() {
            builder = builder.with_region("auto");
        }
        let store = builder.build()?;
        Ok(S3Store {
            store: Arc::new(store),
            prefix: normalize_prefix(&self.prefix),
        })
    }
}

pub struct S3Store {
    store: Arc<dyn ObjectStore>,
    prefix: String,
}

impl S3Store {
    fn object_path(&self, path: &str) -> ObjectPath {
        let clean = normalize_path(path);
        if self.prefix.is_empty() {
            ObjectPath::from(clean)
        } else {
            ObjectPath::from(format!("{}{clean}", self.prefix))
        }
    }

}

impl ProjectStore for S3Store {
    fn list_paths(&self) -> Result<Vec<String>> {
        let store = self.store.clone();
        let prefix = self.prefix.clone();
        block_on(async move {
            let prefix_path = if prefix.is_empty() { None } else { Some(ObjectPath::from(prefix.trim_end_matches('/'))) };
            let mut stream = store.list(prefix_path.as_ref());
            let mut paths = Vec::new();
            while let Some(meta) = stream.try_next().await? {
                let key = meta.location.to_string();
                if key.ends_with('/') {
                    continue;
                }
                let relative = if prefix.is_empty() {
                    normalize_path(&key)
                } else {
                    key.strip_prefix(&prefix).map(normalize_path).unwrap_or_else(|| normalize_path(&key))
                };
                if !relative.is_empty() {
                    paths.push(relative);
                }
            }
            paths.sort();
            Ok(paths)
        })
    }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let store = self.store.clone();
        let object = self.object_path(path);
        block_on(async move {
            let result = store.get(&object).await?;
            Ok(result.bytes().await?.to_vec())
        })
    }
}

fn normalize_prefix(prefix: &str) -> String {
    let clean = normalize_path(prefix).trim_matches('/').to_string();
    if clean.is_empty() {
        String::new()
    } else {
        format!("{clean}/")
    }
}

fn block_on<T: Send>(future: impl std::future::Future<Output = Result<T>> + Send) -> Result<T> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(future))
            .join()
            .map_err(|_| Error::Message("S3 worker thread panicked".into()))?
    })
}

/// Compile a TeX project stored in S3-compatible storage.
pub async fn compile_s3(project: &S3Project, entrypoint: &str) -> Result<PrettyDocument> {
    project.compile(entrypoint).await
}
