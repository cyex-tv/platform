//! Objects to and from files on disk (ADR 0093): an upload of up to 100 MB is written as it
//! arrives and never held in memory.

use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::AsyncWriteExt;

use crate::sigv4::EMPTY_SHA256;
use crate::{Put, S3, StorageError, Store, lock};

/// How long moving one large object may take; the client's own 30 seconds suit small ones.
const LARGE: Duration = Duration::from_secs(180);

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    /// The object or file holds more than the caller allows.
    #[error("larger than {0} bytes")]
    TooLarge(u64),
}

impl Store {
    /// Writes the object to `path` and returns its size; `None` when it isn't there. Stops with
    /// [`FileError::TooLarge`] at the first byte past `max`, whatever size the store announced.
    pub async fn get_to_file(
        &self,
        key: &str,
        path: &Path,
        max: u64,
    ) -> Result<Option<u64>, FileError> {
        match self {
            Self::S3(s3) => s3.get_to_file(key, path, max).await,
            Self::Memory(map) => {
                let Some(object) = lock(map).get(key).cloned() else {
                    return Ok(None);
                };
                let size = object.bytes.len() as u64;
                if size > max {
                    return Err(FileError::TooLarge(max));
                }
                tokio::fs::write(path, &object.bytes).await?;
                Ok(Some(size))
            }
        }
    }

    /// Stores the file at `path`. It is read into memory first, as its hash is part of the
    /// request, so `max` is also the most memory this takes.
    pub async fn put_file(
        &self,
        key: &str,
        path: &Path,
        max: u64,
        put: Put<'_>,
    ) -> Result<(), FileError> {
        if tokio::fs::metadata(path).await?.len() > max {
            return Err(FileError::TooLarge(max));
        }
        let body = Bytes::from(tokio::fs::read(path).await?);
        match self {
            Self::S3(s3) => Ok(s3.put_within(key, body, put, Some(LARGE)).await?),
            Self::Memory(_) => Ok(self.put(key, body, put).await?),
        }
    }
}

impl S3 {
    async fn get_to_file(
        &self,
        key: &str,
        path: &Path,
        max: u64,
    ) -> Result<Option<u64>, FileError> {
        let request = self
            .request(reqwest::Method::GET, key, EMPTY_SHA256, &[])
            .timeout(LARGE);
        let mut response = Self::send(request).await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(Self::failed(response).await.into());
        }
        let mut file = tokio::fs::File::create(path).await?;
        let mut size = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| StorageError::Request(err.to_string()))?
        {
            size += chunk.len() as u64;
            if size > max {
                return Err(FileError::TooLarge(max));
            }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(Some(size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IMMUTABLE;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("cyex-tv-storage-{}-{name}", std::process::id()))
    }

    #[tokio::test]
    async fn objects_go_to_files_and_back_within_the_cap() {
        let store = Store::memory();
        let (from, to) = (temp("from"), temp("to"));
        std::fs::write(&from, b"12345").unwrap();
        let put = Put {
            content_type: "video/mp4",
            cache_control: Some(IMMUTABLE),
        };
        assert!(matches!(
            store.put_file("a", &from, 4, put).await,
            Err(FileError::TooLarge(4))
        ));
        store.put_file("a", &from, 5, put).await.unwrap();
        let object = store.get("a").await.unwrap().unwrap();
        assert_eq!(object.content_type.as_deref(), Some("video/mp4"));
        assert_eq!(object.cache_control.as_deref(), Some(IMMUTABLE));

        assert_eq!(store.get_to_file("b", &to, 5).await.unwrap(), None);
        assert!(matches!(
            store.get_to_file("a", &to, 4).await,
            Err(FileError::TooLarge(4))
        ));
        assert_eq!(store.get_to_file("a", &to, 5).await.unwrap(), Some(5));
        assert_eq!(std::fs::read(&to).unwrap(), b"12345");
        for path in [from, to] {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The real client, against a server that never says how much it will send.
    #[tokio::test]
    async fn a_download_stops_at_the_cap() {
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 4096];
                let _ = socket.read(&mut request).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n0123456789")
                    .await;
            }
        });
        let pairs = [
            ("CYEX_TV_S3_ENDPOINT", format!("http://{address}")),
            ("CYEX_TV_S3_BUCKET", "b".to_owned()),
            ("CYEX_TV_S3_ACCESS_KEY_ID", "id".to_owned()),
            ("CYEX_TV_S3_SECRET_ACCESS_KEY", "secret".to_owned()),
        ];
        let cfg = crate::S3Config::from_source(|name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
        });
        let store = Store::s3(cfg.unwrap().unwrap()).unwrap();
        let path = temp("capped");
        assert!(matches!(
            store.get_to_file("k", &path, 9).await,
            Err(FileError::TooLarge(9))
        ));
        assert_eq!(store.get_to_file("k", &path, 10).await.unwrap(), Some(10));
        assert_eq!(std::fs::read(&path).unwrap(), b"0123456789");
        let _ = std::fs::remove_file(path);
        server.await.unwrap();
    }
}
