//! Profile picture jobs (ADR 0051).
//!
//! - `avatar.transcode` (`{ avatar_id }`): the emote pipeline at the avatar sizes
//!   (`Profile::AVATAR`: the centred square at 32, 64, 128 and 256 px), stored under
//!   `avatars/{sha256}/` with an immutable cache header. WebP first; the picture (and every other
//!   account's picture of the same bytes) is `ready` once they are stored, then AVIF. A file the
//!   media crate refuses marks the picture `failed` with its message, and the account goes back
//!   to its newest ready picture.
//! - `avatar.delete` (`{ sha256, force }`): deletes a hash's files and original and purges their
//!   CDN URLs, once no account's picture names the hash (checked under the hash's lock), or at
//!   once with `force` (a staff removal).

use std::sync::atomic::AtomicBool;

use cyex_tv_db::avatars;
use cyex_tv_db::jobs::Job;
use cyex_tv_media::encode::{self, Encoded, Profile, Variant};
use cyex_tv_media::{AvatarRules, MediaError};
use cyex_tv_storage::{Put, Store, avatar_key, avatar_original_key, cache_control_for};
use serde_json::Value;

use crate::{CancelOnDrop, Ctx, JobError, media_failure};

pub const TRANSCODE: &str = avatars::TRANSCODE_JOB;
pub const DELETE: &str = avatars::DELETE_JOB;

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

/// Decodes and encodes a picture at the avatar sizes. CPU work: run it off the async threads.
pub fn make(bytes: &[u8], cancel: &AtomicBool) -> Result<Encoded, MediaError> {
    encode::transcode_cancellable(bytes, &AvatarRules::limits(), &Profile::AVATAR, cancel)
}

/// Writes `variants` under the picture's folder.
pub async fn store_all(store: &Store, sha_hex: &str, variants: &[Variant]) -> Result<(), JobError> {
    for v in variants {
        let key = avatar_key(sha_hex, &v.name);
        store
            .put(
                &key,
                v.bytes.clone().into(),
                Put {
                    content_type: v.kind.mime(),
                    cache_control: cache_control_for(&key),
                },
            )
            .await
            .map_err(retry)?;
    }
    Ok(())
}

pub async fn transcode(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let avatar_id = job
        .payload
        .get("avatar_id")
        .and_then(Value::as_str)
        .and_then(cyex_tv_db::ids::from_text)
        .ok_or_else(|| JobError::Permanent("the job has no valid avatar_id".into()))?;
    let store = ctx
        .store
        .clone()
        .ok_or_else(|| JobError::Retry("storage isn't configured".into()))?;
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let Some(avatar) = avatars::get(&mut conn, avatar_id).await.map_err(retry)? else {
        // Deleted before its turn (dropped, removed): nothing to make.
        return Ok(());
    };
    drop(conn);
    if avatar.state == "ready" {
        return Ok(());
    }
    let sha_hex = avatars::hex(&avatar.sha256);
    let Some(original) = store
        .get(&avatar_original_key(&sha_hex))
        .await
        .map_err(retry)?
    else {
        let message = "The uploaded file is missing. Upload it again.";
        let mut conn = ctx.db.acquire().await.map_err(retry)?;
        avatars::set_failed(&mut conn, avatar.id, message)
            .await
            .map_err(retry)?;
        return Err(JobError::Permanent(format!(
            "the original of {sha_hex} is missing"
        )));
    };
    let bytes = original.bytes.clone();
    let cancel = CancelOnDrop::default();
    let flag = cancel.flag();
    let made = tokio::task::spawn_blocking(move || make(&bytes, &flag))
        .await
        .map_err(retry)?;
    drop(cancel);
    let encoded = match made {
        Ok(e) => e,
        Err(err) => {
            let failure = media_failure(err);
            if let JobError::Permanent(message) = &failure {
                let mut conn = ctx.db.acquire().await.map_err(retry)?;
                avatars::set_failed(&mut conn, avatar.id, message)
                    .await
                    .map_err(retry)?;
            }
            return Err(failure);
        }
    };
    let webp: Vec<&Variant> = encoded.webp.iter().collect();
    if !store_while_named(&ctx, &store, &avatar.sha256, &encoded.webp, &webp).await? {
        return Ok(());
    }
    let all: Vec<&Variant> = encoded.webp.iter().chain(&encoded.avif).collect();
    if !store_while_named(&ctx, &store, &avatar.sha256, &encoded.avif, &all).await? {
        return Ok(());
    }
    tracing::info!(avatar = %cyex_tv_db::ids::to_text(avatar.id), files = all.len(), "profile picture made");
    Ok(())
}

/// Stores `new` and records `all` as the hash's files, under the hash's lock and only while a
/// picture still names it: a picture deleted while it was encoded (by its owner, a 6th upload,
/// erase or staff) doesn't get its public files made again after `avatar.delete` ran. False
/// when nothing names the hash any more (nothing written).
pub async fn store_while_named(
    ctx: &Ctx,
    store: &Store,
    sha256: &[u8],
    new: &[Variant],
    all: &[&Variant],
) -> Result<bool, JobError> {
    let mut tx = ctx.db.begin().await.map_err(retry)?;
    avatars::lock_content(&mut tx, sha256)
        .await
        .map_err(retry)?;
    if avatars::references(&mut tx, sha256).await.map_err(retry)? == 0 {
        tracing::info!(sha256 = %avatars::hex(sha256), "profile picture deleted while it was made; files not stored");
        return Ok(false);
    }
    store_all(store, &avatars::hex(sha256), new).await?;
    avatars::set_ready_content(&mut tx, sha256, &crate::cosmetics::entries(all))
        .await
        .map_err(retry)?;
    tx.commit().await.map_err(retry)?;
    Ok(true)
}

/// Every name the avatar profile can produce.
pub fn all_names() -> Vec<String> {
    Profile::AVATAR.all_names()
}

pub async fn delete(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let sha_hex = job
        .payload
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| JobError::Permanent("the job has no valid sha256".into()))?
        .to_ascii_lowercase();
    let force = job.payload.get("force").and_then(Value::as_bool) == Some(true);
    let sha: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&sha_hex[i * 2..i * 2 + 2], 16))
        .collect::<Result<_, _>>()
        .map_err(|_| JobError::Permanent("the job has no valid sha256".into()))?;
    let store = ctx
        .store
        .clone()
        .ok_or_else(|| JobError::Retry("storage isn't configured".into()))?;
    // Under the hash's lock, so an upload of the same bytes waits until the files are gone (and
    // then makes them again) or is seen here and keeps them.
    let mut tx = ctx.db.begin().await.map_err(retry)?;
    avatars::lock_content(&mut tx, &sha).await.map_err(retry)?;
    if !force && avatars::references(&mut tx, &sha).await.map_err(retry)? > 0 {
        tracing::info!(sha256 = %sha_hex, "profile picture still in use; files kept");
        return Ok(());
    }
    let names = all_names();
    for name in &names {
        store
            .delete(&avatar_key(&sha_hex, name))
            .await
            .map_err(retry)?;
    }
    store
        .delete(&avatar_original_key(&sha_hex))
        .await
        .map_err(retry)?;
    match &ctx.purge {
        Some(purge) => {
            let urls: Vec<String> = names
                .iter()
                .map(|n| format!("{}/avatars/{sha_hex}/{n}", purge.cdn_url))
                .collect();
            purge.purge(&urls).await?;
        }
        None => {
            tracing::warn!(sha256 = %sha_hex, "no Cloudflare purge token; cached copies expire on their own")
        }
    }
    tx.commit().await.map_err(retry)?;
    tracing::info!(sha256 = %sha_hex, force, "profile picture files deleted");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use cyex_tv_storage::IMMUTABLE;
    use image::{ImageFormat, Rgba, RgbaImage};

    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        RgbaImage::from_fn(w, h, |x, _| Rgba([(x % 255) as u8, 9, 9, 255]))
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[tokio::test]
    async fn a_picture_becomes_four_immutable_squares_under_avatars() {
        let encoded = make(&png(400, 300), &AtomicBool::new(false)).unwrap();
        let store = Store::memory();
        store_all(&store, "abcd", &encoded.webp).await.unwrap();
        let mut keys = store.keys();
        keys.sort();
        assert_eq!(
            keys,
            ["1x", "2x", "4x", "8x"]
                .map(|s| format!("avatars/abcd/{s}.webp"))
                .to_vec()
        );
        let object = store.get("avatars/abcd/8x.webp").await.unwrap().unwrap();
        assert_eq!(object.cache_control.as_deref(), Some(IMMUTABLE));
        assert!(encoded.webp.iter().all(|v| v.width == v.height));
        // Every name a transcode makes is one the delete job removes.
        let names = all_names();
        assert!(
            encoded
                .webp
                .iter()
                .chain(&encoded.avif)
                .all(|v| names.contains(&v.name))
        );
    }
}
