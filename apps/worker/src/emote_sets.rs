//! Jobs for emotes in very many sets (`emotes::INLINE_SLOTS`), queued by the change itself:
//!
//! - `emote.clear_sets` (`{ emote_ids }`): takes deleted and taken-down emotes out of their sets.
//! - `emote.announce` (`{ emote_id, after, was_open }`): tells the sets that an emote changed.
//! - `emote.restore_sets` (`{ emote_id }`): puts a restored emote back in the sets it was in.
//!
//! Each goes through the sets a few at a time, every round in a short transaction of its own. When
//! its turn is up it queues a job for the rest, so nothing else in the queue waits long. Running
//! one again is safe: it goes on with what is left.

use std::time::{Duration, Instant};

use cyex_tv_db::jobs::Job;
use cyex_tv_db::{emotes, ids};
use serde_json::Value;
use sqlx::types::Uuid;

use crate::{Ctx, JobError};

/// Sets (or, for a restore, slots) per round.
const PER_ROUND: i64 = 50;
/// Sets looked up at once for [`announce`].
const PER_READ: i64 = 2000;
/// How long one job goes on before it makes room for others.
const TURN: Duration = Duration::from_secs(20);

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

fn emote_id(job: &Job) -> Result<Uuid, JobError> {
    job.payload["emote_id"]
        .as_str()
        .and_then(ids::from_text)
        .ok_or_else(|| JobError::Permanent("the job has no valid emote_id".into()))
}

pub async fn clear(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let emote_ids: Vec<Uuid> = job.payload["emote_ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(ids::from_text)
        .collect();
    let started = Instant::now();
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    let mut sets = 0;
    loop {
        let done = emotes::clear_next_sets(&mut conn, &emote_ids, PER_ROUND)
            .await
            .map_err(retry)?;
        if done == 0 {
            tracing::info!(
                emotes = emote_ids.len(),
                sets,
                "emotes taken out of their sets"
            );
            return Ok(());
        }
        sets += done;
        if started.elapsed() >= TURN {
            return emotes::clear_later(&mut conn, &emote_ids)
                .await
                .map_err(retry);
        }
    }
}

pub async fn announce(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let id = emote_id(&job)?;
    let mut after = job.payload["after"].as_str().and_then(ids::from_text);
    let was_open = job.payload["was_open"].as_bool().unwrap_or_default();
    let started = Instant::now();
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    loop {
        let sets = emotes::next_sets(&mut conn, id, after, PER_READ)
            .await
            .map_err(retry)?;
        if sets.is_empty() {
            return Ok(());
        }
        for round in sets.chunks(PER_ROUND as usize) {
            emotes::announce_to(&mut conn, id, round, was_open)
                .await
                .map_err(retry)?;
            after = round.last().copied();
            if started.elapsed() >= TURN {
                return emotes::announce_from(&mut conn, id, after, was_open)
                    .await
                    .map_err(retry);
            }
        }
    }
}

pub async fn restore(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let id = emote_id(&job)?;
    let started = Instant::now();
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    loop {
        let done = emotes::restore_next_sets(&mut conn, id, PER_ROUND)
            .await
            .map_err(retry)?;
        if !done.more {
            return Ok(());
        }
        if started.elapsed() >= TURN {
            return emotes::restore_later(&mut conn, id).await.map_err(retry);
        }
    }
}
