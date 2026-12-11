//! Yearly stats (ADR 0066): the Berlin year boundaries, and the year-end snapshot of numbers that
//! only exist as current state. Tracking starts at 2027-01-01 00:00 Europe/Berlin; earlier years
//! are never written.
//!
//! Berlin's New Year is always in winter time (CET, UTC+1), so the boundary of a year is 23:00 UTC
//! of 31 December: no daylight-saving rules are needed, and a summer instant never moves it.

use chrono::{DateTime, Datelike, Duration, TimeZone, Utc};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

/// The first year that is tracked.
pub const FIRST_YEAR: i32 = 2027;
/// The `meta` row that says a year's snapshot is done.
pub const SNAPSHOT_KEY: &str = "snapshot_done";

/// The instant year `year` starts in Berlin (1 January 00:00 CET).
pub fn berlin_year_start(year: i32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year - 1, 12, 31, 23, 0, 0)
        .single()
        .expect("31 December 23:00 exists")
}

/// The Berlin calendar year `at` falls in.
pub fn berlin_year(at: DateTime<Utc>) -> i32 {
    (at + Duration::hours(1)).year()
}

/// The year that needs its snapshot at `now`: the one that just ended, or `None` before 2027 is
/// over (nothing is tracked before [`FIRST_YEAR`]).
pub fn year_to_snapshot(now: DateTime<Utc>) -> Option<i32> {
    let ended = berlin_year(now) - 1;
    (ended >= FIRST_YEAR).then_some(ended)
}

const NIL: Uuid = Uuid::nil();

/// Writes the snapshot of `year` once: when its `meta` row is not there yet, stores the values and
/// the row in one transaction. Returns whether this call wrote it (false: already done, so a
/// restart, a second worker or a catch-up never repeats it). Years before [`FIRST_YEAR`] are
/// refused.
///
/// A snapshot made late (the worker was down over New Year) reads the state of that moment.
pub async fn snapshot_year(conn: &mut PgConnection, year: i32) -> DbResult<bool> {
    if year < FIRST_YEAR {
        return Ok(false);
    }
    let year = i16::try_from(year).unwrap_or(i16::MAX);
    let mut tx = conn.begin().await?;
    let claimed = sqlx::query(
        "INSERT INTO yearly_stats (year, scope, subject_id, key, value)
         VALUES ($1, 'meta', $2, $3, 1) ON CONFLICT DO NOTHING",
    )
    .bind(year)
    .bind(NIL)
    .bind(SNAPSHOT_KEY)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !claimed {
        return Ok(false);
    }
    // Channels showing each emote (the stored count the worker keeps).
    sqlx::query(
        "INSERT INTO yearly_stats (year, scope, subject_id, key, value)
         SELECT $1, 'emote', id, 'channels_using', channel_count FROM emotes
          WHERE channel_count > 0",
    )
    .bind(year)
    .execute(&mut *tx)
    .await?;
    // The size of the biggest live set among an account's channels.
    sqlx::query(
        "INSERT INTO yearly_stats (year, scope, subject_id, key, value)
         SELECT $1, 'account', c.account_id, 'live_set_size', max(m.n)
           FROM channels c
           JOIN (SELECT set_id, count(*) AS n FROM emote_set_members GROUP BY set_id) m
             ON m.set_id = c.active_set_id
          GROUP BY c.account_id",
    )
    .bind(year)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }

    #[test]
    fn the_year_starts_at_midnight_in_berlin_winter_time() {
        assert_eq!(berlin_year_start(2027), at(2026, 12, 31, 23));
        assert_eq!(berlin_year_start(2028), at(2027, 12, 31, 23));
        // A leap year changes nothing about the boundary.
        assert_eq!(berlin_year_start(2029), at(2028, 12, 31, 23));
    }

    #[test]
    fn the_berlin_year_turns_one_hour_before_utc_does() {
        assert_eq!(berlin_year(at(2026, 12, 31, 22)), 2026);
        assert_eq!(berlin_year(at(2026, 12, 31, 23)), 2027);
        assert_eq!(berlin_year(at(2027, 1, 1, 0)), 2027);
        assert_eq!(
            berlin_year(berlin_year_start(2028) - Duration::seconds(1)),
            2027
        );
        assert_eq!(berlin_year(berlin_year_start(2028)), 2028);
    }

    #[test]
    fn summer_time_never_moves_the_boundary() {
        // 2027: summer time runs 28 March to 31 October (UTC+2). Midsummer is still 2027 and
        // the year after still starts at 23:00 UTC, not 22:00.
        assert_eq!(berlin_year(at(2027, 7, 1, 0)), 2027);
        assert_eq!(berlin_year(at(2027, 12, 31, 22)), 2027);
        assert_eq!(berlin_year(at(2027, 12, 31, 23)), 2028);
        // The switch days themselves keep their year.
        assert_eq!(berlin_year(at(2027, 3, 28, 1)), 2027);
        assert_eq!(berlin_year(at(2027, 10, 31, 1)), 2027);
    }

    #[test]
    fn nothing_is_snapshotted_before_2027_is_over() {
        assert_eq!(year_to_snapshot(at(2026, 12, 31, 23)), None);
        assert_eq!(year_to_snapshot(at(2027, 6, 1, 0)), None);
        assert_eq!(year_to_snapshot(at(2027, 12, 31, 22)), None);
        assert_eq!(year_to_snapshot(at(2027, 12, 31, 23)), Some(2027));
        // Catching up weeks late still names the year that ended.
        assert_eq!(year_to_snapshot(at(2028, 1, 20, 12)), Some(2027));
        assert_eq!(year_to_snapshot(at(2029, 1, 1, 0)), Some(2028));
    }
}
