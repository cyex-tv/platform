//! The `emotes.avif_backfill` job: a one-off, restartable clean-up that staff start.
//!
//! Since the worker keeps a still AVIF only where it is smaller than the still WebP of the same
//! size (`cyex_tv_media::encode::avif_still_pays`, ADR 0012 amendment 2026/12/03), pictures made
//! before that still list still AVIFs that are larger. This job removes them, using only the
//! sizes recorded on the pictures: nothing is encoded or downloaded.
//!
//! One job is one batch (200 pictures, newest first). Its payload says where it is:
//! `{"phase": "emotes" | "cosmetics", "before": "<id>"}` (`before` leaves out the first batch;
//! a `batch` count of 1 to 1000 replaces the 200). When a batch is done the job queues the next one
//! in the same transaction as its audit entry, first through the emote files, then through the
//! badge and paint pictures, and stops after the last. A batch that failed for good ends the
//! chain; starting it again begins at the newest and finds nothing to do where it already was.
//!
//! For each picture, under its row lock: the still AVIFs that are not smaller than their WebP
//! (see [`stills_to_drop`]) leave the recorded list, and that is committed. Only then are their
//! objects deleted and their CDN URLs purged (as `files.delete` does), so the list never names a
//! missing file. A delete or purge that fails after the commit does not fail the job (a retry
//! would find nothing to do): it is logged, and the batch's audit entry counts the objects left
//! behind as `orphaned`. Running it again changes nothing.

use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::{audit, cosmetics, files, ids};
use cyex_tv_shared::model::CosmeticKind;
use cyex_tv_storage::{Store, cosmetic_key, emote_key, sigv4};
use serde_json::{Value, json};
use sqlx::Connection;
use sqlx::types::Uuid;

use crate::{Ctx, JobError};

pub const KIND: &str = "emotes.avif_backfill";
/// Pictures per batch.
pub const BATCH: i64 = 200;
const MAX_BATCH: i64 = 1000;
/// The audit action each batch writes (one entry per batch, with counts).
pub const AUDIT_ACTION: &str = "emotes.avif_backfill_batch";

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

/// Which files of one picture the backfill removes: the names of its still AVIFs that are not
/// smaller than the still WebP with the same stem, with their sizes.
///
/// - `variants` is the recorded file list (`name`, `size`, `is_static`, ...).
/// - `animated` is whether the picture is animated. An animated picture's `_static` files are its
///   still ones; its other AVIFs are animated and never touched. On a still picture every AVIF is
///   a still.
/// - A still AVIF with no WebP of the same stem in the list, or without a recorded size, stays:
///   there is nothing to compare it with (the worker keeps such an AVIF too).
/// - WebP files are never removed.
pub fn stills_to_drop(variants: &Value, animated: bool) -> Vec<(String, u64)> {
    let Some(items) = variants.as_array() else {
        return Vec::new();
    };
    let size_of = |name: &str| {
        items
            .iter()
            .find(|v| v["name"].as_str() == Some(name))
            .and_then(|v| v["size"].as_u64())
    };
    let mut out = Vec::new();
    for item in items {
        let Some(name) = item["name"].as_str() else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".avif") else {
            continue;
        };
        let still =
            !animated || item["is_static"].as_bool() == Some(true) || stem.ends_with("_static");
        if !still {
            continue;
        }
        let (Some(avif), Some(webp)) = (item["size"].as_u64(), size_of(&format!("{stem}.webp")))
        else {
            continue;
        };
        if avif >= webp {
            out.push((name.to_owned(), avif));
        }
    }
    out
}

/// The list without the dropped names; every other entry is kept as it is.
fn without(variants: &Value, dropped: &[(String, u64)]) -> Value {
    let kept: Vec<Value> = variants
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|v| {
                    !v["name"]
                        .as_str()
                        .is_some_and(|n| dropped.iter().any(|(d, _)| d == n))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Value::Array(kept)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Emotes,
    Cosmetics,
}

impl Phase {
    fn as_str(self) -> &'static str {
        match self {
            Self::Emotes => "emotes",
            Self::Cosmetics => "cosmetics",
        }
    }
}

/// What one batch did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    scanned: u64,
    changed: u64,
    removed: u64,
    bytes: u64,
    /// Objects the store would not delete after their entries were gone: left behind, unlisted.
    orphaned: u64,
}

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let phase = match job.payload.get("phase").and_then(Value::as_str) {
        None | Some("emotes") => Phase::Emotes,
        Some("cosmetics") => Phase::Cosmetics,
        Some(other) => return Err(JobError::Permanent(format!("unknown phase {other}"))),
    };
    let before = match job.payload.get("before").and_then(Value::as_str) {
        None => None,
        Some(text) => Some(
            ids::from_text(text)
                .ok_or_else(|| JobError::Permanent("the job has no valid before".into()))?,
        ),
    };
    let size = job
        .payload
        .get("batch")
        .and_then(Value::as_i64)
        .unwrap_or(BATCH)
        .clamp(1, MAX_BATCH);
    let store = ctx
        .store
        .clone()
        .ok_or_else(|| JobError::Retry("storage isn't configured".into()))?;

    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let page = match phase {
        Phase::Emotes => files::ids_with_variants_before(&mut conn, before, size).await,
        Phase::Cosmetics => {
            cosmetics::image_ids_with_variants_before(&mut conn, before, size).await
        }
    }
    .map_err(retry)?;
    drop(conn);

    let mut counts = Counts::default();
    for id in &page {
        let done = match phase {
            Phase::Emotes => emote_file(&ctx, &store, *id).await?,
            Phase::Cosmetics => cosmetic_image(&ctx, &store, *id).await?,
        };
        counts.scanned += 1;
        if let Some((removed, bytes, orphaned)) = done {
            counts.changed += 1;
            counts.removed += removed;
            counts.bytes += bytes;
            counts.orphaned += orphaned;
        }
    }

    // The next batch: this phase's older pictures, or the other phase from its newest.
    let full = i64::try_from(page.len()).is_ok_and(|n| n >= size);
    let next = match (phase, page.last()) {
        (_, Some(last)) if full => Some(json!({
            "phase": phase.as_str(), "before": ids::to_text(*last), "batch": size,
        })),
        (Phase::Emotes, _) => Some(json!({ "phase": "cosmetics", "batch": size })),
        (Phase::Cosmetics, _) => None,
    };
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let mut tx = conn.begin().await.map_err(retry)?;
    audit::write(
        &mut tx,
        &audit::NewEntry {
            actor: None,
            action: AUDIT_ACTION,
            target_kind: "job",
            target_id: &job.id.to_string(),
            before: None,
            after: Some(json!({
                "phase": phase.as_str(),
                "scanned": counts.scanned,
                "changed": counts.changed,
                "removed": counts.removed,
                "bytes": counts.bytes,
                "orphaned": counts.orphaned,
                "last": next.is_none(),
            })),
        },
    )
    .await
    .map_err(retry)?;
    if let Some(next) = &next {
        jobs::enqueue(&mut tx, KIND, next, 5).await.map_err(retry)?;
    }
    tx.commit().await.map_err(retry)?;
    tracing::info!(
        phase = phase.as_str(),
        scanned = counts.scanned,
        changed = counts.changed,
        removed = counts.removed,
        bytes = counts.bytes,
        orphaned = counts.orphaned,
        done = next.is_none(),
        "avif backfill batch"
    );
    Ok(())
}

/// One emote file: `Some((files removed, bytes freed, objects left behind))` when it changed.
async fn emote_file(
    ctx: &Ctx,
    store: &Store,
    id: Uuid,
) -> Result<Option<(u64, u64, u64)>, JobError> {
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let mut tx = conn.begin().await.map_err(retry)?;
    let Some(file) = files::lock(&mut tx, id).await.map_err(retry)? else {
        return Ok(None);
    };
    if file.purged_at.is_some() {
        return Ok(None);
    }
    let drop = stills_to_drop(&file.variants, file.frame_count > 1);
    if drop.is_empty() {
        return Ok(None);
    }
    let sha_hex = sigv4::hex(&file.sha256);
    let keys: Vec<String> = drop.iter().map(|(n, _)| emote_key(&sha_hex, n)).collect();
    files::set_variants(&mut tx, file.id, &without(&file.variants, &drop))
        .await
        .map_err(retry)?;
    // The list is right once this commits; only then are the objects deleted, so a failed commit
    // never leaves a list that names missing files.
    tx.commit().await.map_err(retry)?;
    let orphaned = remove(ctx, store, &keys).await;
    let (removed, bytes) = totals(&drop);
    Ok(Some((removed, bytes, orphaned)))
}

/// One badge or paint picture, the same.
async fn cosmetic_image(
    ctx: &Ctx,
    store: &Store,
    id: Uuid,
) -> Result<Option<(u64, u64, u64)>, JobError> {
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let mut tx = conn.begin().await.map_err(retry)?;
    let Some(image) = cosmetics::lock_image(&mut tx, id).await.map_err(retry)? else {
        return Ok(None);
    };
    let Some(kind) = CosmeticKind::parse(&image.kind) else {
        return Ok(None);
    };
    let drop = stills_to_drop(&image.variants, image.animated);
    if drop.is_empty() {
        return Ok(None);
    }
    let sha_hex = sigv4::hex(&image.sha256);
    let keys: Vec<String> = drop
        .iter()
        .map(|(n, _)| cosmetic_key(kind.as_str(), &sha_hex, n))
        .collect();
    cosmetics::set_image_variants(&mut tx, image.id, &without(&image.variants, &drop))
        .await
        .map_err(retry)?;
    // The list is right once this commits; only then are the objects deleted, so a failed commit
    // never leaves a list that names missing files.
    tx.commit().await.map_err(retry)?;
    let orphaned = remove(ctx, store, &keys).await;
    let (removed, bytes) = totals(&drop);
    Ok(Some((removed, bytes, orphaned)))
}

fn totals(drop: &[(String, u64)]) -> (u64, u64) {
    (
        drop.len() as u64,
        drop.iter().map(|(_, bytes)| *bytes).sum(),
    )
}

/// Deletes the objects and purges their CDN URLs, as a takedown does, after the list was
/// committed. A failure here never fails the job (a retry would find nothing to do): it is logged
/// with the keys, and the objects that could not be deleted are returned. Without a purge token
/// the cached copies expire on their own (they are immutable, and nothing links to these names
/// any more).
async fn remove(ctx: &Ctx, store: &Store, keys: &[String]) -> u64 {
    let mut orphaned = 0;
    for key in keys {
        if let Err(err) = store.delete(key).await {
            orphaned += 1;
            tracing::warn!(%key, error = %err, "avif backfill: object not deleted, left unlisted");
        }
    }
    match &ctx.purge {
        Some(purge) => {
            let urls: Vec<String> = keys
                .iter()
                .map(|key| format!("{}/{key}", purge.cdn_url))
                .collect();
            if let Err(err) = purge.purge(&urls).await {
                tracing::warn!(?keys, error = %err, "avif backfill: CDN purge failed");
            }
        }
        None => tracing::warn!(
            files = keys.len(),
            "no Cloudflare purge token; cached copies expire on their own"
        ),
    }
    orphaned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64, is_static: bool) -> Value {
        let format = if name.ends_with(".avif") {
            "avif"
        } else {
            "webp"
        };
        json!({ "name": name, "format": format, "size": size, "is_static": is_static })
    }

    fn names(drop: Vec<(String, u64)>) -> Vec<String> {
        drop.into_iter().map(|(n, _)| n).collect()
    }

    #[test]
    fn a_still_avif_that_is_not_smaller_than_its_webp_goes() {
        let list = json!([
            file("1x.webp", 1000, false),
            file("1x.avif", 1500, false), // larger: goes
            file("2x.webp", 2000, false),
            file("2x.avif", 2000, false), // equal: goes (the worker keeps only smaller)
            file("3x.webp", 3000, false),
            file("3x.avif", 2999, false), // smaller: stays
        ]);
        assert_eq!(
            stills_to_drop(&list, false),
            [("1x.avif".to_owned(), 1500), ("2x.avif".to_owned(), 2000)]
        );
    }

    #[test]
    fn an_animated_pictures_animated_avif_is_never_touched() {
        let list = json!([
            file("1x.webp", 1000, false),
            file("1x.avif", 5000, false), // animated AVIF, however large
            file("1x_static.webp", 100, true),
            file("1x_static.avif", 300, true), // its still: goes
            file("2x_static.webp", 400, true),
            file("2x_static.avif", 200, true), // smaller: stays
        ]);
        assert_eq!(names(stills_to_drop(&list, true)), ["1x_static.avif"]);
        // The same list on a still picture: every AVIF is a still, so the first goes too.
        assert_eq!(
            names(stills_to_drop(&list, false)),
            ["1x.avif", "1x_static.avif"]
        );
    }

    #[test]
    fn a_static_name_marks_a_still_even_without_the_flag() {
        let list = json!([
            { "name": "1x_static.webp", "size": 10 },
            { "name": "1x_static.avif", "size": 20 },
        ]);
        assert_eq!(names(stills_to_drop(&list, true)), ["1x_static.avif"]);
    }

    #[test]
    fn nothing_to_compare_means_nothing_goes() {
        let list = json!([
            file("1x.avif", 9000, false), // no WebP of the stem
            file("2x.webp", 100, false),
            { "name": "2x.avif" }, // no recorded size
            { "name": "3x.webp" },
            file("3x.avif", 9000, false), // the WebP has no size
            file("128.webp", 50, false),
            file("128_static.avif", 90, true), // a different stem
        ]);
        assert!(stills_to_drop(&list, false).is_empty());
        assert!(stills_to_drop(&json!([]), false).is_empty());
        assert!(stills_to_drop(&Value::Null, false).is_empty());
        assert!(stills_to_drop(&json!({ "name": "1x.avif" }), false).is_empty());
    }

    #[test]
    fn webp_files_are_never_dropped_whatever_their_size() {
        let list = json!([
            file("1x.webp", 9000, false),
            file("1x.avif", 100, false),
            file("1x_static.webp", 9000, true),
        ]);
        assert!(stills_to_drop(&list, false).is_empty());
        assert!(stills_to_drop(&list, true).is_empty());
    }

    #[test]
    fn the_list_keeps_every_other_entry_untouched() {
        let list = json!([
            { "name": "1x.webp", "size": 10, "url": "", "extra": 1 },
            { "name": "1x.avif", "size": 20 },
        ]);
        let drop = stills_to_drop(&list, false);
        let kept = without(&list, &drop);
        assert_eq!(
            kept,
            json!([{ "name": "1x.webp", "size": 10, "url": "", "extra": 1 }])
        );
        // Running it again finds nothing.
        assert!(stills_to_drop(&kept, false).is_empty());
        assert_eq!(without(&kept, &[]), kept);
    }
}
