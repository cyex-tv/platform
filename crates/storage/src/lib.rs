//! Object storage (ADR 0003): Cloudflare R2 in production, an S3 server locally (Versity Gateway in dev and CI), all through the S3 API;
//! an in-memory store for tests.
//!
//! Key layout:
//! - `emotes/{sha256}/{variant}`: public, immutable, served at `cdn.cyex.tv`;
//! - `originals/{sha256}`: never public;
//! - `cosmetics/badges/{sha256}/{variant}` and `cosmetics/paints/{sha256}/{variant}`: chat
//!   cosmetics (ADR 0015), public and immutable like emotes;
//! - `originals/cosmetics/{sha256}`: cosmetic originals, never public;
//! - `uploads/{id}`: a direct upload (ADR 0036) until it is finalized or expires, never public.
//!
//! The media bucket (ADR 0093, [`S3Config::from_media_source`]) holds `uploads/{id}` and
//! `offline-screens/{sha256}/{file}`: public, immutable, served at `CYEX_TV_MEDIA_URL`.

pub mod files;
pub mod sigv4;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use chrono::Utc;
use cyex_tv_shared::config::ConfigError;
use url::Url;

use crate::sigv4::{Credentials, EMPTY_SHA256};

/// `Cache-Control` for emote files: they never change under one key.
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The `Cache-Control` an object under `key` is stored with. Public files are keyed by the
/// sha256 of their original (`emotes/{sha256}/..`, `cosmetics/badges|paints/{sha256}/..`), so one
/// key never changes and is cached for a year. Everything else (the private `originals/`) has none.
pub fn cache_control_for(key: &str) -> Option<&'static str> {
    const ADDRESSED: [&str; 6] = [
        "emotes/",
        "cosmetics/badges/",
        "cosmetics/paints/",
        "cosmetics/fonts/",
        "avatars/",
        "offline-screens/",
    ];
    ADDRESSED
        .iter()
        .any(|prefix| key.starts_with(prefix))
        .then_some(IMMUTABLE)
}

pub fn emote_key(sha256_hex: &str, variant: &str) -> String {
    format!("emotes/{sha256_hex}/{variant}")
}

pub fn original_key(sha256_hex: &str) -> String {
    format!("originals/{sha256_hex}")
}

/// Where a cosmetic picture's files go: `kind` is `badge` or `paint` (ADR 0015).
pub fn cosmetic_key(kind: &str, sha256_hex: &str, variant: &str) -> String {
    format!("{}/{variant}", cosmetic_prefix(kind, sha256_hex))
}

/// The folder a cosmetic picture's files share; `{cdn}/{prefix}` is its `host`.
pub fn cosmetic_prefix(kind: &str, sha256_hex: &str) -> String {
    format!("cosmetics/{kind}s/{sha256_hex}")
}

/// Where a name font's files go (ADR 0094), by the hash of the font.
pub fn name_font_key(sha256_hex: &str, file: &str) -> String {
    format!("cosmetics/fonts/{sha256_hex}/{file}")
}

/// A cosmetic picture's original. Kept apart from emote originals so a takedown's deletion of
/// `originals/{sha256}` never touches it.
/// Where a profile picture's files go (ADR 0051): `avatars/{sha256}/{variant}`, shared by every
/// account that uploaded the same bytes.
pub fn avatar_key(sha256_hex: &str, variant: &str) -> String {
    format!("avatars/{sha256_hex}/{variant}")
}

/// Where a profile picture's original is kept (not public).
pub fn avatar_original_key(sha256_hex: &str) -> String {
    format!("originals/avatars/{sha256_hex}")
}

/// The folder of an offline screen's files (ADR 0093), shared by every account with the same bytes.
pub fn offline_screen_prefix(sha256_hex: &str) -> String {
    format!("offline-screens/{sha256_hex}")
}

/// One file of an offline screen: `1080.mp4`, `poster.webp`, ..
pub fn offline_screen_key(sha256_hex: &str, file: &str) -> String {
    format!("{}/{file}", offline_screen_prefix(sha256_hex))
}

pub fn cosmetic_original_key(sha256_hex: &str) -> String {
    format!("originals/cosmetics/{sha256_hex}")
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("storage request failed: {0}")]
    Request(String),
    #[error("storage answered {status}: {body}")]
    Status { status: u16, body: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub bytes: Bytes,
    pub content_type: Option<String>,
    pub cache_control: Option<String>,
}

/// The key a direct upload is written to before it is finalized (ADR 0036).
pub fn upload_key(id: &str) -> String {
    format!("uploads/{id}")
}

/// A presigned `PUT` for one object: the client sends the body to `url` with exactly `headers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresignedPut {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Put<'a> {
    pub content_type: &'a str,
    pub cache_control: Option<&'a str>,
}

/// Where objects go. Cheap to clone.
#[derive(Clone)]
pub enum Store {
    S3(Arc<S3>),
    Memory(Arc<Mutex<HashMap<String, Object>>>),
}

impl Store {
    pub fn memory() -> Self {
        Self::Memory(Arc::default())
    }

    pub fn s3(cfg: S3Config) -> Result<Self, reqwest::Error> {
        Ok(Self::S3(Arc::new(S3::new(cfg)?)))
    }

    pub async fn put(&self, key: &str, body: Bytes, put: Put<'_>) -> Result<(), StorageError> {
        match self {
            Self::S3(s3) => s3.put(key, body, put).await,
            Self::Memory(map) => {
                lock(map).insert(
                    key.to_owned(),
                    Object {
                        bytes: body,
                        content_type: Some(put.content_type.to_owned()),
                        cache_control: put.cache_control.map(str::to_owned),
                    },
                );
                Ok(())
            }
        }
    }

    pub async fn get(&self, key: &str) -> Result<Option<Object>, StorageError> {
        match self {
            Self::S3(s3) => s3.get(key).await,
            Self::Memory(map) => Ok(lock(map).get(key).cloned()),
        }
    }

    pub async fn exists(&self, key: &str) -> Result<bool, StorageError> {
        match self {
            Self::S3(s3) => s3.head(key).await,
            Self::Memory(map) => Ok(lock(map).contains_key(key)),
        }
    }

    /// The size of an object without reading it (`HEAD`); `None` when it isn't there.
    pub async fn size_of(&self, key: &str) -> Result<Option<u64>, StorageError> {
        match self {
            Self::S3(s3) => s3.size_of(key).await,
            Self::Memory(map) => Ok(lock(map).get(key).map(|o| o.bytes.len() as u64)),
        }
    }

    /// Deleting what isn't there is fine.
    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        match self {
            Self::S3(s3) => s3.delete(key).await,
            Self::Memory(map) => {
                lock(map).remove(key);
                Ok(())
            }
        }
    }

    /// A presigned `PUT` of `key`: exactly `content_length` bytes of `content_type`, valid for
    /// `expires`. `None` when the store has no address browsers can reach
    /// (`CYEX_TV_S3_UPLOAD_ENDPOINT` unset). The memory store gives a `memory:` URL; tests write
    /// the object with [`Store::put`] instead.
    pub fn presign_put(
        &self,
        key: &str,
        content_type: &str,
        content_length: u64,
        expires: Duration,
    ) -> Option<PresignedPut> {
        let headers = vec![
            ("content-length".to_owned(), content_length.to_string()),
            ("content-type".to_owned(), content_type.to_owned()),
        ];
        match self {
            Self::S3(s3) => s3.presign_put(key, headers, expires),
            Self::Memory(_) => Some(PresignedPut {
                url: format!("memory:///{key}"),
                headers,
            }),
        }
    }

    /// The keys held, sorted. Memory store only; for tests.
    pub fn keys(&self) -> Vec<String> {
        match self {
            Self::S3(_) => Vec::new(),
            Self::Memory(map) => {
                let mut keys: Vec<String> = lock(map).keys().cloned().collect();
                keys.sort();
                keys
            }
        }
    }
}

fn lock(
    map: &Mutex<HashMap<String, Object>>,
) -> std::sync::MutexGuard<'_, HashMap<String, Object>> {
    // A panic while holding the lock leaves the map usable; take it anyway.
    map.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// S3 settings from `CYEX_TV_S3_*`.
#[derive(Clone, Debug)]
pub struct S3Config {
    /// `https://<account>.r2.cloudflarestorage.com`, or `http://127.0.0.1:9000` for the dev S3 server.
    pub endpoint: Url,
    pub bucket: String,
    pub credentials: Credentials,
    /// The S3 address browsers send direct uploads to (`CYEX_TV_S3_UPLOAD_ENDPOINT`, ADR 0036),
    /// when it isn't `endpoint` (which is often private). `None`: no direct uploads.
    pub upload_endpoint: Option<Url>,
}

impl S3Config {
    /// `None` when no endpoint is set (tests and the api, which writes nothing yet).
    pub fn from_source(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, ConfigError> {
        let Some(endpoint) = get("CYEX_TV_S3_ENDPOINT").filter(|v| !v.trim().is_empty()) else {
            return Ok(None);
        };
        let endpoint = Url::parse(endpoint.trim()).map_err(|err| ConfigError::Invalid {
            name: "CYEX_TV_S3_ENDPOINT",
            reason: err.to_string(),
        })?;
        let need = |name: &'static str| {
            get(name)
                .filter(|v| !v.trim().is_empty())
                .map(|v| v.trim().to_owned())
                .ok_or(ConfigError::Missing(name))
        };
        let upload_endpoint = match get("CYEX_TV_S3_UPLOAD_ENDPOINT")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
        {
            None => None,
            Some(raw) => Some(browser_address("CYEX_TV_S3_UPLOAD_ENDPOINT", &raw)?),
        };
        Ok(Some(Self {
            upload_endpoint,
            endpoint,
            bucket: need("CYEX_TV_S3_BUCKET")?,
            credentials: Credentials {
                access_key_id: need("CYEX_TV_S3_ACCESS_KEY_ID")?,
                secret_access_key: need("CYEX_TV_S3_SECRET_ACCESS_KEY")?,
                // R2 takes `auto`; the dev server takes anything.
                region: get("CYEX_TV_S3_REGION").unwrap_or_else(|| "auto".to_owned()),
            },
        }))
    }

    /// The media bucket's settings (`CYEX_TV_MEDIA_S3_*`, ADR 0093). `None` with any of them
    /// missing: the feature is off. Browsers upload to the endpoint itself.
    pub fn from_media_source(
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, ConfigError> {
        let value = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let (Some(endpoint), Some(bucket), Some(access_key_id), Some(secret_access_key)) = (
            value("CYEX_TV_MEDIA_S3_ENDPOINT"),
            value("CYEX_TV_MEDIA_S3_BUCKET"),
            value("CYEX_TV_MEDIA_S3_ACCESS_KEY_ID"),
            value("CYEX_TV_MEDIA_S3_SECRET_ACCESS_KEY"),
        ) else {
            return Ok(None);
        };
        let endpoint = browser_address("CYEX_TV_MEDIA_S3_ENDPOINT", &endpoint)?;
        Ok(Some(Self {
            upload_endpoint: Some(endpoint.clone()),
            endpoint,
            bucket,
            credentials: Credentials {
                access_key_id,
                secret_access_key,
                region: value("CYEX_TV_MEDIA_S3_REGION").unwrap_or_else(|| "auto".to_owned()),
            },
        }))
    }
}

/// An address browsers send bytes to: never over plain HTTP, except to this machine.
fn browser_address(name: &'static str, raw: &str) -> Result<Url, ConfigError> {
    let url = Url::parse(raw).map_err(|err| ConfigError::Invalid {
        name,
        reason: err.to_string(),
    })?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && local) {
        return Err(ConfigError::Invalid {
            name,
            reason: "use an https:// address".to_owned(),
        });
    }
    Ok(url)
}

pub struct S3 {
    http: reqwest::Client,
    cfg: S3Config,
}

impl S3 {
    pub fn new(cfg: S3Config) -> Result<Self, reqwest::Error> {
        // Built without a crypto provider (see the workspace Cargo.toml); use ring.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { http, cfg })
    }

    /// The signed request for `key`, path-style (`{endpoint}/{bucket}/{key}`).
    fn request(
        &self,
        method: reqwest::Method,
        key: &str,
        payload_sha256: &str,
        extra: &[(&str, &str)],
    ) -> reqwest::RequestBuilder {
        let path = sigv4::object_path(&self.cfg.bucket, key);
        let mut url = self.cfg.endpoint.clone();
        url.set_path(&path);
        let host = match url.port() {
            Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
            None => url.host_str().unwrap_or_default().to_owned(),
        };
        let now = Utc::now();
        let mut headers = vec![
            ("host".to_owned(), host),
            ("x-amz-content-sha256".to_owned(), payload_sha256.to_owned()),
            (
                "x-amz-date".to_owned(),
                now.format("%Y%m%dT%H%M%SZ").to_string(),
            ),
        ];
        for (k, v) in extra {
            headers.push(((*k).to_owned(), (*v).to_owned()));
        }
        let auth = sigv4::authorization(
            &self.cfg.credentials,
            method.as_str(),
            &url,
            &path,
            &headers,
            payload_sha256,
            now,
        );
        let mut request = self.http.request(method, url).header("authorization", auth);
        for (k, v) in headers.iter().filter(|(k, _)| k != "host") {
            request = request.header(k, v);
        }
        request
    }

    async fn send(request: reqwest::RequestBuilder) -> Result<reqwest::Response, StorageError> {
        request
            .send()
            .await
            .map_err(|err| StorageError::Request(err.to_string()))
    }

    async fn failed(response: reqwest::Response) -> StorageError {
        let status = response.status().as_u16();
        let body: String = response
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(300)
            .collect();
        StorageError::Status { status, body }
    }

    /// See [`Store::presign_put`].
    fn presign_put(
        &self,
        key: &str,
        mut headers: Vec<(String, String)>,
        expires: Duration,
    ) -> Option<PresignedPut> {
        let base = self.cfg.upload_endpoint.as_ref()?;
        let path = sigv4::object_path(&self.cfg.bucket, key);
        let host = match base.port() {
            Some(port) => format!("{}:{port}", base.host_str().unwrap_or_default()),
            None => base.host_str().unwrap_or_default().to_owned(),
        };
        let mut signed = headers.clone();
        signed.push(("host".to_owned(), host));
        let url = sigv4::presigned_url(
            &self.cfg.credentials,
            "PUT",
            base,
            &path,
            &signed,
            u32::try_from(expires.as_secs()).unwrap_or(u32::MAX),
            Utc::now(),
        );
        headers.sort();
        Some(PresignedPut {
            url: url.to_string(),
            headers,
        })
    }

    /// Creates the bucket if it doesn't exist (local setup and tests; R2's bucket is made by the
    /// owner).
    pub async fn ensure_bucket(&self) -> Result<(), StorageError> {
        let path = format!("/{}", self.cfg.bucket);
        let mut url = self.cfg.endpoint.clone();
        url.set_path(&path);
        let host = match url.port() {
            Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
            None => url.host_str().unwrap_or_default().to_owned(),
        };
        let now = Utc::now();
        let headers = vec![
            ("host".to_owned(), host),
            ("x-amz-content-sha256".to_owned(), EMPTY_SHA256.to_owned()),
            (
                "x-amz-date".to_owned(),
                now.format("%Y%m%dT%H%M%SZ").to_string(),
            ),
        ];
        let auth = sigv4::authorization(
            &self.cfg.credentials,
            "PUT",
            &url,
            &path,
            &headers,
            EMPTY_SHA256,
            now,
        );
        let mut request = self.http.put(url).header("authorization", auth);
        for (k, v) in headers.iter().filter(|(k, _)| k != "host") {
            request = request.header(k, v);
        }
        let response = Self::send(request).await?;
        // 409: it exists (BucketAlreadyOwnedByYou).
        if response.status().is_success() || response.status() == reqwest::StatusCode::CONFLICT {
            Ok(())
        } else {
            Err(Self::failed(response).await)
        }
    }

    async fn put(&self, key: &str, body: Bytes, put: Put<'_>) -> Result<(), StorageError> {
        self.put_within(key, body, put, None).await
    }

    /// `put` with its own time limit instead of the client's.
    async fn put_within(
        &self,
        key: &str,
        body: Bytes,
        put: Put<'_>,
        limit: Option<Duration>,
    ) -> Result<(), StorageError> {
        let hash = sigv4::sha256_hex(&body);
        let mut extra = vec![("content-type", put.content_type)];
        if let Some(cache) = put.cache_control {
            extra.push(("cache-control", cache));
        }
        let mut request = self
            .request(reqwest::Method::PUT, key, &hash, &extra)
            .body(body);
        if let Some(limit) = limit {
            request = request.timeout(limit);
        }
        let response = Self::send(request).await?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(Self::failed(response).await)
        }
    }

    async fn get(&self, key: &str) -> Result<Option<Object>, StorageError> {
        let response =
            Self::send(self.request(reqwest::Method::GET, key, EMPTY_SHA256, &[])).await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(Self::failed(response).await);
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let content_type = header("content-type");
        let cache_control = header("cache-control");
        let bytes = response
            .bytes()
            .await
            .map_err(|err| StorageError::Request(err.to_string()))?;
        Ok(Some(Object {
            bytes,
            content_type,
            cache_control,
        }))
    }

    async fn head(&self, key: &str) -> Result<bool, StorageError> {
        let response =
            Self::send(self.request(reqwest::Method::HEAD, key, EMPTY_SHA256, &[])).await?;
        match response.status() {
            s if s.is_success() => Ok(true),
            reqwest::StatusCode::NOT_FOUND => Ok(false),
            _ => Err(Self::failed(response).await),
        }
    }

    async fn size_of(&self, key: &str) -> Result<Option<u64>, StorageError> {
        let response =
            Self::send(self.request(reqwest::Method::HEAD, key, EMPTY_SHA256, &[])).await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(Self::failed(response).await);
        }
        // The header itself: `content_length()` is the size of the (empty) body of a HEAD.
        response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .map(Some)
            .ok_or_else(|| StorageError::Request("no content-length on a HEAD".to_owned()))
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let response =
            Self::send(self.request(reqwest::Method::DELETE, key, EMPTY_SHA256, &[])).await?;
        if response.status().is_success() || response.status() == reqwest::StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(Self::failed(response).await)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn content_addressed_files_are_immutable_and_originals_are_not() {
        let sha = "ab".repeat(32);
        for key in [
            emote_key(&sha, "1x.webp"),
            cosmetic_key("badge", &sha, "1x.webp"),
            cosmetic_key("paint", &sha, "4x.avif"),
            avatar_key(&sha, "8x_static.webp"),
            offline_screen_key(&sha, "1080.mp4"),
        ] {
            assert_eq!(cache_control_for(&key), Some(IMMUTABLE), "{key}");
        }
        for key in [
            original_key(&sha),
            cosmetic_original_key(&sha),
            avatar_original_key(&sha),
            upload_key("ab"),
        ] {
            assert_eq!(cache_control_for(&key), None, "{key}");
        }
        assert_eq!(IMMUTABLE, "public, max-age=31536000, immutable");
    }

    #[test]
    fn keys_follow_adr_0003() {
        assert_eq!(emote_key("ab12", "2x.webp"), "emotes/ab12/2x.webp");
        assert_eq!(original_key("ab12"), "originals/ab12");
        assert_eq!(
            cosmetic_key("badge", "ab12", "1x.webp"),
            "cosmetics/badges/ab12/1x.webp"
        );
        assert_eq!(cosmetic_prefix("paint", "ab12"), "cosmetics/paints/ab12");
        assert_eq!(cosmetic_original_key("ab12"), "originals/cosmetics/ab12");
    }

    #[tokio::test]
    async fn the_memory_store_behaves_like_a_bucket() {
        let store = Store::memory();
        assert_eq!(store.get("a").await.unwrap(), None);
        store
            .put(
                "a",
                Bytes::from_static(b"hi"),
                Put {
                    content_type: "image/webp",
                    cache_control: Some(IMMUTABLE),
                },
            )
            .await
            .unwrap();
        let got = store.get("a").await.unwrap().unwrap();
        assert_eq!(got.bytes, Bytes::from_static(b"hi"));
        assert_eq!(got.content_type.as_deref(), Some("image/webp"));
        assert!(store.exists("a").await.unwrap());
        assert_eq!(store.size_of("a").await.unwrap(), Some(2));
        assert_eq!(store.size_of("b").await.unwrap(), None);
        store.delete("a").await.unwrap();
        store.delete("a").await.unwrap();
        assert!(!store.exists("a").await.unwrap());
    }

    fn load(pairs: &[(&str, &str)]) -> Result<Option<S3Config>, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        S3Config::from_source(|name| map.get(name).cloned())
    }

    #[test]
    fn the_media_bucket_is_off_until_every_part_is_set() {
        let load = |pairs: &[(&str, &str)]| {
            let map: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            S3Config::from_media_source(|name| map.get(name).cloned())
        };
        let full = [
            ("CYEX_TV_MEDIA_S3_ENDPOINT", "https://media.example.test"),
            ("CYEX_TV_MEDIA_S3_BUCKET", "media"),
            ("CYEX_TV_MEDIA_S3_ACCESS_KEY_ID", "id"),
            ("CYEX_TV_MEDIA_S3_SECRET_ACCESS_KEY", "secret"),
        ];
        for missing in 0..full.len() {
            let mut pairs = full.to_vec();
            pairs[missing].1 = " ";
            assert!(load(&pairs).unwrap().is_none(), "{}", full[missing].0);
        }
        let cfg = load(&full).unwrap().unwrap();
        assert_eq!(cfg.upload_endpoint.as_ref(), Some(&cfg.endpoint));
        assert_eq!(cfg.credentials.region, "auto");
        let mut plain = full.to_vec();
        plain[0].1 = "http://media.example.test";
        assert!(load(&plain).is_err(), "plain http");
    }

    #[test]
    fn s3_config_needs_every_part() {
        assert!(load(&[]).unwrap().is_none());
        let full = [
            ("CYEX_TV_S3_ENDPOINT", "http://127.0.0.1:9000"),
            ("CYEX_TV_S3_BUCKET", "cyex-tv-cdn"),
            ("CYEX_TV_S3_ACCESS_KEY_ID", "id"),
            ("CYEX_TV_S3_SECRET_ACCESS_KEY", "secret"),
        ];
        let cfg = load(&full).unwrap().unwrap();
        assert_eq!(cfg.credentials.region, "auto");
        assert_eq!(cfg.upload_endpoint, None);
        let with = |v: &str| {
            let mut pairs = full.to_vec();
            pairs.push(("CYEX_TV_S3_UPLOAD_ENDPOINT", v));
            load(&pairs)
        };
        assert_eq!(
            with("https://upload.example.test")
                .unwrap()
                .unwrap()
                .upload_endpoint,
            Some(Url::parse("https://upload.example.test").unwrap())
        );
        assert!(with("http://127.0.0.1:9000").unwrap().is_some());
        assert!(with("http://upload.example.test").is_err(), "plain http");
        assert!(with("not a url").is_err());
        assert_eq!(
            load(&full[..3]).unwrap_err(),
            ConfigError::Missing("CYEX_TV_S3_SECRET_ACCESS_KEY")
        );
    }
}
