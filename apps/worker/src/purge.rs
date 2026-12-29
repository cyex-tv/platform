//! The `files.delete` job (takedown): a taken-down file's objects are deleted
//! from storage, and the folder they were in purged from Cloudflare's cache. It can run long after
//! the takedown, so it looks again under the file's row lock: once staff lifted the block and the
//! same bytes were uploaded again, the files stay.
//!
//! An account deletion (`"reason": "account_deleted"`) and the hourly clean-up (`"unused"`: its
//! last emote was deleted longer ago than a restore reaches) queue it too, for files no live emote
//! uses. Those run under the file's row lock and only while the file is still marked purged and
//! unused: an upload of the same bytes in the meantime revives the file instead.
//!
//! Purging needs a Cloudflare API token with Cache Purge on the `cyex.tv` zone
//! (`CYEX_TV_CLOUDFLARE_ZONE_ID`, `CYEX_TV_CLOUDFLARE_PURGE_TOKEN`). Without one the objects are
//! still deleted, and the cached copies expire on their own; a warning says so.

use chrono::{DateTime, Utc};
use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::{emotes, files, ids};
use cyex_tv_shared::permissions;
use cyex_tv_storage::{emote_key, sigv4};
use reqwest::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use url::Url;

use crate::{Ctx, JobError};

pub const KIND: &str = "files.delete";
/// URLs per purge request (Cloudflare's limit on most plans).
pub const PURGE_BATCH: usize = 30;
/// Why a file no emote uses goes ([`queue_unused`]).
const UNUSED: &str = "unused";
/// Files with no emote left that one clean-up deletes, and how far apart: the zone takes only a
/// few prefix purges a minute.
pub const UNUSED_BATCH: i64 = 200;
const UNUSED_APART: chrono::Duration = chrono::Duration::seconds(15);

/// Where and how to purge.
#[derive(Clone)]
pub struct Purge {
    pub http: reqwest::Client,
    /// `https://api.cloudflare.com/client/v4/` (tests point it elsewhere).
    pub api: Url,
    pub zone_id: String,
    pub token: String,
    /// The CDN origin, without a trailing slash: `https://cdn.cyex.tv`.
    pub cdn_url: String,
}

impl std::fmt::Debug for Purge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Purge")
            .field("api", &self.api.as_str())
            .field("zone_id", &self.zone_id)
            .field("token", &"<redacted>")
            .field("cdn_url", &self.cdn_url)
            .finish()
    }
}

impl Purge {
    /// From `CYEX_TV_CLOUDFLARE_*` and `CYEX_TV_CDN_URL`; `None` without a token.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, reqwest::Error> {
        let (Some(zone_id), Some(token)) = (
            get("CYEX_TV_CLOUDFLARE_ZONE_ID").filter(|v| !v.trim().is_empty()),
            get("CYEX_TV_CLOUDFLARE_PURGE_TOKEN").filter(|v| !v.trim().is_empty()),
        ) else {
            return Ok(None);
        };
        let _ = rustls::crypto::ring::default_provider().install_default();
        Ok(Some(Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()?,
            // A constant; it parses.
            api: Url::parse("https://api.cloudflare.com/client/v4/").expect("a valid URL"),
            zone_id: zone_id.trim().to_owned(),
            token: token.trim().to_owned(),
            cdn_url: get("CYEX_TV_CDN_URL")
                .unwrap_or_else(|| "https://cdn.cyex.tv".to_owned())
                .trim_end_matches('/')
                .to_owned(),
        }))
    }

    /// Purges `urls`, in batches Cloudflare takes.
    pub async fn purge(&self, urls: &[String]) -> Result<(), JobError> {
        for batch in urls.chunks(PURGE_BATCH) {
            self.ask(&json!({ "files": batch }))
                .await?
                .map_err(|(_, said)| JobError::Retry(said))?;
        }
        Ok(())
    }

    /// Purges everything the CDN has of one folder (`emotes/<sha256>/`), whose files `keys` were
    /// deleted: a copy is kept for each query it was asked for with, and a URL names only one. A
    /// zone that doesn't take prefixes has the files' own URLs purged instead.
    pub async fn purge_folder(&self, keys: &[String]) -> Result<(), JobError> {
        let Some((folder, _)) = keys.first().and_then(|key| key.rsplit_once('/')) else {
            return Ok(());
        };
        let host = self
            .cdn_url
            .split_once("://")
            .map_or(self.cdn_url.as_str(), |(_, host)| host);
        let prefix = format!("{host}/{folder}/");
        match self.ask(&json!({ "prefixes": [prefix] })).await? {
            Ok(()) => Ok(()),
            Err((status, said))
                if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS =>
            {
                tracing::warn!(%said, "purging by prefix was refused; purging the URLs instead");
                let urls: Vec<String> = keys
                    .iter()
                    .map(|key| format!("{}/{key}", self.cdn_url))
                    .collect();
                self.purge(&urls).await
            }
            Err((_, said)) => Err(JobError::Retry(said)),
        }
    }

    /// One purge request: done, or refused with this status and answer.
    async fn ask(&self, body: &Value) -> Result<Result<(), (StatusCode, String)>, JobError> {
        let endpoint = self
            .api
            .join(&format!("zones/{}/purge_cache", self.zone_id))
            .map_err(|err| JobError::Permanent(err.to_string()))?;
        let response = self
            .http
            .post(endpoint)
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|err| JobError::Retry(format!("purge request: {err}")))?;
        let status = response.status();
        let answer: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() || answer["success"] != true {
            return Ok(Err((status, format!("purge answered {status}: {answer}"))));
        }
        Ok(Ok(()))
    }
}

/// Queues the deletion of files no emote is left to use: every emote made from them was deleted
/// longer ago than it can be restored. Returns how many.
pub async fn queue_unused(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let mut tx = db.begin().await?;
    let files = files::mark_unused_purged(&mut tx, restorable(), UNUSED_BATCH).await?;
    let mut wait = chrono::Duration::zero();
    for file in &files {
        jobs::enqueue_in(
            &mut tx,
            KIND,
            &json!({ "file_id": ids::to_text(*file), "reason": UNUSED }),
            jobs::REMOVAL_ATTEMPTS,
            wait,
        )
        .await?;
        wait += UNUSED_APART;
    }
    tx.commit().await?;
    Ok(files.len() as u64)
}

/// An emote deleted before this can't be restored any more: an hour more than the restore window,
/// so the two never meet at its edge.
fn restorable() -> DateTime<Utc> {
    Utc::now() - chrono::Duration::days(permissions::RESTORE_DAYS) - chrono::Duration::hours(1)
}

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let file_id = job
        .payload
        .get("file_id")
        .and_then(Value::as_str)
        .and_then(cyex_tv_db::ids::from_text)
        .ok_or_else(|| JobError::Permanent("the job has no valid file_id".into()))?;
    let store = ctx
        .store
        .clone()
        .ok_or_else(|| JobError::Retry("storage isn't configured".into()))?;
    if job.payload.get("reason").and_then(Value::as_str).is_some() {
        return orphan(ctx, store, file_id).await;
    }
    let mut tx = ctx.db.begin().await.map_err(retry)?;
    let file = files::lock(&mut tx, file_id)
        .await
        .map_err(retry)?
        .ok_or_else(|| JobError::Permanent("the file is gone".into()))?;
    if !files::still_down(&mut tx, file.id, restorable())
        .await
        .map_err(retry)?
    {
        tracing::info!(file = %cyex_tv_db::ids::to_text(file.id), "file uploaded again since its takedown; not deleted");
        return Ok(());
    }
    delete_objects(&ctx, &store, &file).await?;
    // Its emotes are taken down and show nowhere, so the sets that still hold one stay as they are.
    emotes::defer_set_versions(&mut tx, true)
        .await
        .map_err(retry)?;
    files::set_variants(&mut tx, file.id, &json!([]))
        .await
        .map_err(retry)?;
    tx.commit().await.map_err(retry)?;
    Ok(())
}

/// A file no emote is left to use: deleted under its lock, unless it was revived or is in use.
async fn orphan(
    ctx: Ctx,
    store: cyex_tv_storage::Store,
    file_id: sqlx::types::Uuid,
) -> Result<(), JobError> {
    let mut tx = ctx.db.begin().await.map_err(retry)?;
    let file = files::lock(&mut tx, file_id)
        .await
        .map_err(retry)?
        .ok_or_else(|| JobError::Permanent("the file is gone".into()))?;
    if file.purged_at.is_none() {
        tracing::info!(file = %cyex_tv_db::ids::to_text(file.id), "file uploaded again; not deleted");
        return Ok(());
    }
    if files::in_use(&mut tx, file.id).await.map_err(retry)? {
        files::keep(&mut tx, file.id).await.map_err(retry)?;
        tx.commit().await.map_err(retry)?;
        tracing::info!(file = %cyex_tv_db::ids::to_text(file.id), "file in use again; not deleted");
        return Ok(());
    }
    delete_objects(&ctx, &store, &file).await?;
    files::set_variants(&mut tx, file.id, &json!([]))
        .await
        .map_err(retry)?;
    tx.commit().await.map_err(retry)?;
    Ok(())
}

/// Deletes every object of a file and purges its folder on the CDN.
async fn delete_objects(
    ctx: &Ctx,
    store: &cyex_tv_storage::Store,
    file: &files::File,
) -> Result<(), JobError> {
    let sha_hex = sigv4::hex(&file.sha256);
    // The recorded names, plus every name the encoder can make: a transcode that was queued or
    // running at takedown time writes files the record doesn't know about yet.
    let mut names: Vec<String> = file
        .variants
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for name in cyex_tv_media::encode::all_names() {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let keys: Vec<String> = names.iter().map(|n| emote_key(&sha_hex, n)).collect();
    // The original first: when this stops half-way, an upload of the same bytes finds it missing
    // and makes them all again.
    store.delete(&file.storage_key).await.map_err(retry)?;
    for key in &keys {
        store.delete(key).await.map_err(retry)?;
    }

    // Purge before forgetting the names, so a failed purge is retried with them.
    match &ctx.purge {
        Some(purge) => purge.purge_folder(&keys).await?,
        None => tracing::warn!(
            file = %cyex_tv_db::ids::to_text(file.id),
            "no Cloudflare purge token; cached copies expire on their own"
        ),
    }
    tracing::info!(file = %cyex_tv_db::ids::to_text(file.id), objects = keys.len() + 1, "files deleted");
    Ok(())
}
