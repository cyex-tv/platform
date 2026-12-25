//! The `cosmetic.paint_avif` job (ADR 0096): the 2x and 4x sizes of an animated paint as animated
//! AVIF, added next to its WebP files. It takes minutes, so it is queued once the paint is ready to
//! use and runs in a lane of its own, on one core, where uploads never wait behind it.
//!
//! A size is made only where its WebP is large ([`MIN_WEBP_BYTES`]) and has no AVIF yet, and kept
//! only when it is smaller. Files are stored first and listed after, under the picture's row lock.
//! Running the job again finds nothing to do.

use std::time::Duration;

use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::{DbError, cosmetics as db, ids};
use cyex_tv_media::encode::Variant;
use cyex_tv_media::paint_avif;
use cyex_tv_shared::model::{CosmeticKind, EmoteFile};
use cyex_tv_storage::sigv4;
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::cosmetics::{entries, job_picture_limits, profile, store_all};
use crate::{CancelOnDrop, Ctx, JobError, Limits, media_failure};

pub const KIND: &str = "cosmetic.paint_avif";
/// Below this an animated WebP is light enough already.
pub const MIN_WEBP_BYTES: u32 = 100 * 1024;
/// The largest file made, 1024×256: the encoder needs about 270 MB for it and twice that for
/// 2048×256, and an upload may be in the works next to this lane, in the same 1 GB.
pub const MAX_FILE_PX: u32 = 1024 * 256;
/// Larger uploads are left with their WebP: decoding and scaling them takes the memory instead.
pub const MAX_FRAME_PX: i64 = 2 * 1024 * 1024;
const ATTEMPTS: i32 = 3;

/// The longest paint is about 160 million pixels at the two sizes together, at 3 s a million on a
/// fast core; a server core may need three times that.
pub const LIMITS: Limits = Limits {
    lease: Duration::from_secs(50 * 60),
    timeout: Duration::from_secs(45 * 60),
    poll: Duration::from_secs(10),
};

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

fn files_of(variants: &Value) -> Vec<EmoteFile> {
    serde_json::from_value(variants.clone()).unwrap_or_default()
}

/// The listed animated WebP of a size.
fn webp<'a>(files: &'a [EmoteFile], stem: &str) -> Option<&'a EmoteFile> {
    let name = format!("{stem}.webp");
    files.iter().find(|f| f.name == name)
}

/// The sizes of an animated picture still to be made.
pub fn missing(files: &[EmoteFile]) -> Vec<&'static str> {
    paint_avif::STEMS
        .into_iter()
        .filter(|stem| {
            webp(files, stem).is_some_and(|f| {
                f.size >= MIN_WEBP_BYTES && u32::from(f.width) * u32::from(f.height) <= MAX_FILE_PX
            }) && !files.iter().any(|f| f.name == format!("{stem}.avif"))
        })
        .collect()
}

fn wanted(image: &db::Image) -> bool {
    image.animated
        && i64::from(image.width) * i64::from(image.height) <= MAX_FRAME_PX
        && image.kind == CosmeticKind::Paint.as_str()
        && !missing(&files_of(&image.variants)).is_empty()
}

/// Queues the job for a picture that has just been made. `payload` is the transcode job's: it
/// carries the picture's ID and the limits it was uploaded under.
pub async fn queue_if_wanted(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
    payload: &Value,
) -> Result<bool, DbError> {
    let Some(image) = db::get_image(conn, id).await?.filter(wanted) else {
        return Ok(false);
    };
    tracing::info!(image = %ids::to_text(image.id), "paint queued for its larger avif sizes");
    jobs::enqueue(conn, KIND, payload, ATTEMPTS).await?;
    Ok(true)
}

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let id = job
        .payload
        .get("image_id")
        .and_then(Value::as_str)
        .and_then(ids::from_text)
        .ok_or_else(|| JobError::Permanent("the job has no valid image_id".into()))?;
    let store = ctx
        .store
        .clone()
        .ok_or_else(|| JobError::Retry("storage isn't configured".into()))?;
    let gone = || JobError::Permanent("the image is gone".into());

    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let image = db::get_image(&mut conn, id)
        .await
        .map_err(retry)?
        .ok_or_else(gone)?;
    drop(conn);
    if !wanted(&image) {
        return Ok(());
    }
    let stems = missing(&files_of(&image.variants));
    let original = store
        .get(&image.storage_key)
        .await
        .map_err(retry)?
        .ok_or_else(|| JobError::Permanent(format!("{} is missing", image.storage_key)))?;
    let limits = job_picture_limits(CosmeticKind::Paint, &job.payload);
    // The guard stops the thread when the time limit or a shutdown drops this future.
    let cancel = CancelOnDrop::default();
    let flag = cancel.flag();
    let made = tokio::task::spawn_blocking(move || {
        paint_avif::make(
            &original.bytes,
            &limits,
            profile(CosmeticKind::Paint),
            &stems,
            &flag,
        )
    })
    .await
    .map_err(retry)?
    .map_err(media_failure)?;
    drop(cancel);

    let before = files_of(&image.variants);
    let smaller = |v: &Variant, files: &[EmoteFile]| {
        v.name
            .strip_suffix(".avif")
            .and_then(|stem| webp(files, stem))
            .is_some_and(|webp| v.bytes.len() < webp.size as usize)
    };
    let kept: Vec<Variant> = made.into_iter().filter(|v| smaller(v, &before)).collect();
    if kept.is_empty() {
        return Ok(());
    }
    store_all(
        &store,
        CosmeticKind::Paint,
        &sigv4::hex(&image.sha256),
        &kept,
    )
    .await?;

    let mut tx = ctx.db.begin().await.map_err(retry)?;
    let image = db::lock_image(&mut tx, id)
        .await
        .map_err(retry)?
        .ok_or_else(gone)?;
    // The picture may have been made again meanwhile: only add to what it lists now.
    let now = files_of(&image.variants);
    let added: Vec<&Variant> = kept
        .iter()
        .filter(|v| smaller(v, &now) && !now.iter().any(|f| f.name == v.name))
        .collect();
    let (Value::Array(mut list), Value::Array(more)) = (image.variants, entries(&added)) else {
        return Err(JobError::Permanent(
            "the image's files aren't a list".into(),
        ));
    };
    list.extend(more);
    db::set_image_variants(&mut tx, id, &Value::Array(list))
        .await
        .map_err(retry)?;
    tx.commit().await.map_err(retry)?;
    tracing::info!(image = %ids::to_text(id), files = added.len(), "larger avif sizes added");
    Ok(())
}

/// Queues the job for the paints made before it existed, newest first, one at a time while none
/// waits. Like [`crate::remake::Remake`], the place it has reached is kept in memory only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Backfill {
    before: Option<Uuid>,
    done: bool,
}

/// Pictures looked at per tick.
const PAGE: i64 = 200;

impl Backfill {
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Queues the next paint that lacks a size, unless one is still waiting. Whether it did.
    pub async fn tick(&mut self, pool: &PgPool) -> Result<bool, DbError> {
        if self.done {
            return Ok(false);
        }
        let mut conn = pool.acquire().await?;
        if jobs::active(&mut conn, KIND).await? {
            return Ok(false);
        }
        let page = db::image_ids_with_variants_before(&mut conn, self.before, PAGE).await?;
        let images = db::images(&mut conn, &page).await?;
        for id in &page {
            self.before = Some(*id);
            if images.iter().any(|i| i.id == *id && wanted(i)) {
                let mut payload = json!({ "image_id": ids::to_text(*id) });
                // The limits it was uploaded under, as a remake uses them.
                if let Some(limits) = db::image_limits(&mut conn, *id).await? {
                    payload["limits"] = limits;
                }
                return queue_if_wanted(&mut conn, *id, &payload).await;
            }
        }
        self.done = page.is_empty();
        Ok(false)
    }
}

/// Runs the lane until `stop`. A job cut short by the shutdown goes back in the queue at once
/// instead of waiting for its lease to run out.
pub async fn lane(ctx: Ctx, handlers: crate::Handlers, stop: tokio::sync::watch::Receiver<bool>) {
    let mut stopping = stop.clone();
    tokio::select! {
        () = crate::run_lane(ctx.clone(), handlers, LIMITS, stop) => {}
        // Dropping the lane sets the encoder's cancel flag.
        _ = stopping.wait_for(|stop| *stop) => {}
    }
    let given_back = async {
        let mut conn = ctx.db.acquire().await?;
        jobs::give_back_running(&mut conn, KIND).await
    };
    match given_back.await {
        Ok(0) => {}
        Ok(n) => tracing::info!(jobs = n, "paint avif job put back for the next start"),
        Err(err) => tracing::warn!(error = %err, "putting the paint avif job back failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyex_tv_shared::model::ImageFormat;

    fn file(name: &str, size: u32) -> EmoteFile {
        EmoteFile {
            name: name.into(),
            format: if name.ends_with("avif") {
                ImageFormat::Avif
            } else {
                ImageFormat::Webp
            },
            scale: 2,
            width: 512,
            height: 128,
            size,
            is_static: name.contains("_static"),
            url: String::new(),
            mime: String::new(),
        }
    }

    #[test]
    fn only_large_animated_webps_without_an_avif_are_made() {
        let big = MIN_WEBP_BYTES;
        assert_eq!(
            missing(&[
                file("1x.webp", big),
                file("2x.webp", big),
                file("4x.webp", big)
            ]),
            ["2x", "4x"]
        );
        assert_eq!(
            missing(&[
                file("2x.webp", big),
                file("2x.avif", 10),
                file("4x.webp", big - 1),
                file("4x_static.webp", big),
            ]),
            [""; 0]
        );
        assert_eq!(
            missing(&[file("2x_static.avif", 5), file("2x.webp", big)]),
            ["2x"]
        );
        // A very wide paint gets its 2x only.
        let wide = EmoteFile {
            width: 2048,
            height: 256,
            ..file("4x.webp", big)
        };
        assert_eq!(missing(&[file("2x.webp", big), wide]), ["2x"]);
    }

    #[test]
    fn a_claim_outlasts_its_longest_run() {
        const { assert!(LIMITS.lease.as_secs() > LIMITS.timeout.as_secs()) };
    }
}
