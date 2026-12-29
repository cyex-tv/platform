//! Channel set schedules (ADR 0065): a channel switches its active set by itself, once ("Subathon
//! from Fri 18:00 until Mon 08:00") or every week ("Night every day 23:00-07:00"), in the owner's
//! time zone, and goes back to its normal set (the one picked by hand) when the window ends. A
//! hand pick during a window wins until the next scheduled start. Overlapping schedules are
//! refused when saved.
//!
//! Kept in one place so it can be removed: this module, `gql/set_schedules.rs`, one migration,
//! the minute loop in `main.rs` and the `hand_pick` line in `catalog::update_channel_settings`.
//!
//! The switch itself is a hand switch's path (`catalog::switch_active_set`), so clients get the
//! normal `channel.active_set_changed` event. The minute loop of every api instance applies due
//! windows; the channel row's lock lets one of them do it. Saving, removing and reading the
//! schedules apply them too, so the page always tells the truth.

pub mod windows;

use async_graphql::{Enum, InputObject, SimpleObject};
use chrono::{DateTime, TimeDelta, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::set_schedules::{self as db, NewSchedule, Schedule, State};
use cyex_tv_db::{channels, ids, sets};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{EditorPermission, Platform, SetKind, SetVisibility};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, forbidden, load_set, not_found, parse_id, switch_active_set};
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views::time;
use windows::Rule;

/// Schedules one channel may have.
pub const MAX_SCHEDULES: i64 = 10;

#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
pub enum SetScheduleKind {
    /// From one time until another, once.
    Once,
    /// On some days of each week, between two local times.
    Weekly,
}

/// One schedule of a channel.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetSchedule {
    pub id: String,
    pub set_id: String,
    pub set_name: String,
    pub kind: SetScheduleKind,
    /// The IANA zone its times are in ("Europe/Berlin").
    pub time_zone: String,
    /// `ONCE`: when it starts and ends (RFC 3339).
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    /// `WEEKLY`: the days it starts on, 1 Monday .. 7 Sunday, and its local times ("23:00").
    /// An end at or before the start is the next day.
    pub days: Vec<i32>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

/// The next change on a channel's schedules.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetScheduleNext {
    /// When (RFC 3339).
    pub at: String,
    /// True when a schedule starts then; false when the running one ends.
    pub starts: bool,
    /// The set active after it (none when the channel goes back to no set), and its name.
    pub set_id: Option<String>,
    pub set_name: Option<String>,
}

/// A channel's schedules and what they do now.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetSchedules {
    /// Oldest first.
    pub schedules: Vec<SetSchedule>,
    /// The channel's active set now, and its name.
    pub active_set_id: Option<String>,
    pub active_set_name: Option<String>,
    /// The schedule whose window runs now, when it is in charge (a hand pick may have replaced
    /// its set until the next start).
    pub running_id: Option<String>,
    /// The channel's normal set during a running window. Null means no set.
    pub return_set_id: Option<String>,
    /// What happens next; none without schedules ahead.
    pub next: Option<SetScheduleNext>,
}

/// A new schedule. `ONCE` takes `startsAt` and `endsAt`; `WEEKLY` takes `days`, `startTime` and
/// `endTime`. Times are local to `timeZone`: "2026-12-18T18:00" and "23:00".
#[derive(InputObject, Clone, Debug)]
pub struct SetScheduleInput {
    pub set_id: String,
    pub kind: SetScheduleKind,
    pub time_zone: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub days: Option<Vec<i32>>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

fn rule_of(s: &Schedule) -> Option<Rule> {
    match s.kind.as_str() {
        "once" => Some(Rule::Once {
            starts: s.starts_at?,
            ends: s.ends_at?,
        }),
        "weekly" => Some(Rule::Weekly {
            days: u8::try_from(s.days?).ok()?,
            start: u16::try_from(s.start_minute?).ok()?,
            end: u16::try_from(s.end_minute?).ok()?,
            zone: windows::zone(&s.time_zone)?,
        }),
        _ => None,
    }
}

/// The schedules with their rules; rows that don't make a rule (a zone the database dropped) are
/// left out.
fn rules_of(rows: Vec<Schedule>) -> Vec<(Schedule, Rule)> {
    rows.into_iter()
        .filter_map(|s| rule_of(&s).map(|r| (s, r)))
        .collect()
}

/// What to do to a channel now: the set to switch to (`Some(None)` clears it) and the new state.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Plan {
    switch: Option<Option<Uuid>>,
    state: Option<State>,
}

/// Decides what the schedules do to a channel whose active set is `active`, given what they did
/// before (`state`) and the window running now (`running`: schedule, its set, window start).
/// - A new window (another schedule, or the next window of the same one) switches to its set.
///   The set to go back to is the active one, unless a window was already running (back to back),
///   which keeps the one it had.
/// - The window that was running is over: back to the normal set.
/// - A hand pick during a window changed the normal set already (`hand_pick`), so its end changes
///   nothing then.
fn plan(active: Option<Uuid>, state: &State, running: Option<(Uuid, Uuid, DateTime<Utc>)>) -> Plan {
    match running {
        Some((id, _, from)) if state.running_id == Some(id) && state.running_from == Some(from) => {
            Plan {
                switch: None,
                state: None,
            }
        }
        Some((id, set, from)) => Plan {
            switch: (active != Some(set)).then_some(Some(set)),
            state: Some(State {
                running_id: Some(id),
                running_from: Some(from),
                normal_set_id: if state.running_id.is_some() {
                    state.normal_set_id
                } else {
                    active
                },
            }),
        },
        None if state.running_id.is_some() => Plan {
            switch: (active != state.normal_set_id).then_some(state.normal_set_id),
            state: Some(State::default()),
        },
        None => Plan {
            switch: None,
            state: None,
        },
    }
}

/// A channel after its schedules were applied.
struct Applied {
    channel: channels::Channel,
    schedules: Vec<(Schedule, Rule)>,
    state: State,
}

/// Applies a channel's schedules at `now`, in the caller's transaction: drops ended one-offs,
/// starts a due window or ends a finished one through the hand switch's path. `None` for a
/// channel that is gone.
async fn apply(
    conn: &mut PgConnection,
    channel_id: Uuid,
    now: DateTime<Utc>,
) -> ApiResult<Option<Applied>> {
    let Some((active, state)) = db::lock(&mut *conn, channel_id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let Some(mut channel) = channels::get(&mut *conn, channel_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    db::delete_ended(&mut *conn, channel_id, now)
        .await
        .map_err(db_error)?;
    let schedules = rules_of(db::list(&mut *conn, channel_id).await.map_err(db_error)?);
    let rules: Vec<Rule> = schedules.iter().map(|(_, r)| r.clone()).collect();
    let running = windows::running(&rules, now).map(|(i, w)| {
        let s = &schedules[i].0;
        (s.id, s.set_id, w.starts)
    });
    let step = plan(active, &state, running);
    if let Some(to) = step.switch {
        channel = switch_active_set(&mut *conn, &channel, to).await?;
        record_audit(
            &mut *conn,
            None,
            Audit::new(
                "channel.set_schedule_switched",
                "channel",
                &ids::to_text(channel_id),
            )
            .change(
                Some(json!({ "active_set_id": active.map(ids::to_text) })),
                Some(json!({
                    "active_set_id": to.map(ids::to_text),
                    "schedule_id": running.map(|(id, _, _)| ids::to_text(id)),
                })),
            )
            .subject(Some(channel.account_id)),
        )
        .await?;
    }
    let state = match step.state {
        Some(new) => {
            db::save_state(&mut *conn, channel_id, &new)
                .await
                .map_err(db_error)?;
            new
        }
        None => state,
    };
    Ok(Some(Applied {
        channel,
        schedules,
        state,
    }))
}

/// Applies due windows on every channel with schedules. Run every minute by every api instance;
/// the channel row's lock lets one of them switch. How many channels switched.
pub async fn apply_due(state: &AppState) -> ApiResult<usize> {
    let mut conn = errors::conn(state).await?;
    let channels = db::due_channels(&mut conn).await.map_err(db_error)?;
    let now = Utc::now();
    let mut switched = 0;
    for id in channels {
        let mut tx = conn.begin().await.map_err(sqlx_error)?;
        let before = channels::get(&mut tx, id)
            .await
            .map_err(db_error)?
            .and_then(|c| c.active_set_id);
        match apply(&mut tx, id, now).await {
            Ok(Some(done)) => {
                tx.commit().await.map_err(sqlx_error)?;
                if done.channel.active_set_id != before {
                    switched += 1;
                }
            }
            Ok(None) => {}
            Err(err) => {
                tracing::warn!(channel = %ids::to_text(id), error = %err.message, "applying a set schedule failed");
            }
        }
    }
    Ok(switched)
}

/// A hand pick of the channel's active set: while a window runs, it becomes the set to go back to.
pub async fn hand_pick(
    conn: &mut PgConnection,
    channel_id: Uuid,
    set_id: Option<Uuid>,
) -> ApiResult<()> {
    db::hand_pick(conn, channel_id, set_id)
        .await
        .map_err(db_error)
}

/// What an account editor of a channel's owner may do with its schedules (ADR 0014, amendment
/// 2026/12/22; owner, 2026/12/22).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    None,
    /// See them: `sets` or `channels`, who pick the channel's active set by hand.
    Read,
    /// Add and remove them too: `schedules`.
    Write,
}

fn reach(flags: &crate::editors::Flags) -> Reach {
    if flags.contains(&EditorPermission::Schedules) {
        Reach::Write
    } else if flags.contains(&EditorPermission::Sets) || flags.contains(&EditorPermission::Channels)
    {
        Reach::Read
    } else {
        Reach::None
    }
}

/// Who sees and manages a channel's schedules: its owner, or the owner's account editors. Changing
/// them needs `schedules`; seeing them, `schedules`, `sets` or `channels` (`write` false). The
/// channel and whether the caller is an editor.
async fn channel_for(
    conn: &mut PgConnection,
    caller: &Caller,
    platform: Platform,
    id: &str,
    write: bool,
) -> ApiResult<(channels::Channel, bool)> {
    let ch = channels::find(&mut *conn, platform, id.trim())
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if ch.account_id == caller.account_id {
        return Ok((ch, false));
    }
    let flags = crate::editors::editor_flags(&mut *conn, ch.account_id, caller.account_id).await?;
    match (reach(&flags), write) {
        (Reach::Write, _) | (Reach::Read, false) => Ok((ch, true)),
        (Reach::Read, true) => Err(forbidden(
            "Only the channel owner and account editors with the set schedules permission can schedule its sets.",
        )),
        (Reach::None, _) => Err(forbidden(
            "Only the channel owner and their account editors can schedule its sets.",
        )),
    }
}

fn view(s: &Schedule) -> SetSchedule {
    let minute = |m: Option<i16>| m.and_then(|m| u16::try_from(m).ok()).map(windows::hhmm);
    SetSchedule {
        id: ids::to_text(s.id),
        set_id: ids::to_text(s.set_id),
        set_name: s.set_name.clone(),
        kind: if s.kind == "once" {
            SetScheduleKind::Once
        } else {
            SetScheduleKind::Weekly
        },
        time_zone: s.time_zone.clone(),
        starts_at: s.starts_at.map(time),
        ends_at: s.ends_at.map(time),
        days: s.days.map_or_else(Vec::new, |d| {
            (0..7)
                .filter(|i| d & (1 << i) != 0)
                .map(|i| i + 1)
                .collect()
        }),
        start_time: minute(s.start_minute),
        end_time: minute(s.end_minute),
    }
}

async fn set_name(conn: &mut PgConnection, id: Option<Uuid>) -> ApiResult<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    Ok(sets::get(conn, id).await.map_err(db_error)?.map(|s| s.name))
}

async fn overview(
    conn: &mut PgConnection,
    applied: &Applied,
    now: DateTime<Utc>,
) -> ApiResult<SetSchedules> {
    let rules: Vec<Rule> = applied.schedules.iter().map(|(_, r)| r.clone()).collect();
    let active = applied.channel.active_set_id;
    // The running schedule is in charge unless a hand pick replaced its set.
    let running = windows::running(&rules, now)
        .map(|(i, _)| &applied.schedules[i].0)
        .filter(|s| applied.state.running_id == Some(s.id) && active == Some(s.set_id))
        .map(|s| s.id);
    let mut change = windows::next_change(&rules, now);
    // An end that changes nothing (a hand pick is the set to go back to): the next start instead.
    if change.is_some_and(|n| n.starts.is_none() && applied.state.normal_set_id == active) {
        change = rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.next_start(now).map(|w| (i, w.starts)))
            .min_by_key(|(_, at)| *at)
            .map(|(i, at)| windows::Next {
                at,
                starts: Some(i),
            });
    }
    let next = match change {
        Some(n) => {
            let set_id = match n.starts {
                Some(i) => Some(applied.schedules[i].0.set_id),
                None => applied.state.normal_set_id,
            };
            Some(SetScheduleNext {
                at: time(n.at),
                starts: n.starts.is_some(),
                set_id: set_id.map(ids::to_text),
                set_name: set_name(&mut *conn, set_id).await?,
            })
        }
        None => None,
    };
    Ok(SetSchedules {
        schedules: applied.schedules.iter().map(|(s, _)| view(s)).collect(),
        active_set_id: active.map(ids::to_text),
        active_set_name: set_name(&mut *conn, active).await?,
        running_id: running.map(ids::to_text),
        return_set_id: applied.state.normal_set_id.map(ids::to_text),
        next,
    })
}

/// A channel's schedules and what they do now. Applies due windows first.
pub async fn channel_set_schedules(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
) -> ApiResult<SetSchedules> {
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (ch, _) = channel_for(&mut tx, caller, platform, id, false).await?;
    let now = Utc::now();
    let applied = apply(&mut tx, ch.id, now).await?.ok_or_else(not_found)?;
    let out = overview(&mut tx, &applied, now).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// The new schedule's row and rule, checked.
fn checked(input: &SetScheduleInput, now: DateTime<Utc>) -> ApiResult<(&str, Rule, NewParts)> {
    let zone_name = input.time_zone.trim();
    let zone = windows::zone(zone_name)
        .ok_or_else(|| bad("bad_schedule", "Pick a time zone from the list."))?;
    match input.kind {
        SetScheduleKind::Once => {
            let at = |raw: &Option<String>, what: &str| {
                raw.as_deref()
                    .and_then(|r| windows::parse_local(r, &zone))
                    .ok_or_else(|| bad("bad_schedule", format!("Pick a {what} date and time.")))
            };
            let starts = at(&input.starts_at, "start")?;
            let ends = at(&input.ends_at, "end")?;
            if ends <= starts {
                return Err(bad("bad_schedule", "The end must come after the start."));
            }
            if ends <= now {
                return Err(bad("bad_schedule", "That time is already over."));
            }
            if starts > now + TimeDelta::days(windows::MAX_AHEAD_DAYS) {
                return Err(bad(
                    "bad_schedule",
                    "A switch can start at most a year ahead.",
                ));
            }
            if ends - starts > TimeDelta::days(windows::MAX_ONCE_DAYS) {
                return Err(bad(
                    "bad_schedule",
                    "A one-off switch can last at most 31 days. For longer, pick the set by hand.",
                ));
            }
            Ok((
                zone_name,
                Rule::Once { starts, ends },
                NewParts {
                    kind: "once",
                    starts_at: Some(starts),
                    ends_at: Some(ends),
                    ..NewParts::default()
                },
            ))
        }
        SetScheduleKind::Weekly => {
            let listed = input.days.as_deref().unwrap_or_default();
            if listed.len() > 7 {
                return Err(bad("bad_schedule", "Pick each day once."));
            }
            let mut days = 0u8;
            for d in listed {
                if !(1..=7).contains(d) {
                    return Err(bad("bad_schedule", "Days are 1 (Monday) to 7 (Sunday)."));
                }
                days |= 1 << (d - 1);
            }
            if days == 0 {
                return Err(bad("bad_schedule", "Pick at least one day."));
            }
            let at = |raw: &Option<String>, what: &str| {
                raw.as_deref()
                    .and_then(windows::parse_hhmm)
                    .ok_or_else(|| bad("bad_schedule", format!("Pick a {what} time.")))
            };
            let start = at(&input.start_time, "start")?;
            let end = at(&input.end_time, "end")?;
            if start == end {
                return Err(bad("bad_schedule", "Start and end can't be the same time."));
            }
            Ok((
                zone_name,
                Rule::Weekly {
                    days,
                    start,
                    end,
                    zone,
                },
                NewParts {
                    kind: "weekly",
                    days: Some(i16::from(days)),
                    start_minute: i16::try_from(start).ok(),
                    end_minute: i16::try_from(end).ok(),
                    ..NewParts::default()
                },
            ))
        }
    }
}

#[derive(Debug, Default)]
struct NewParts {
    kind: &'static str,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    days: Option<i16>,
    start_minute: Option<i16>,
    end_minute: Option<i16>,
}

/// The first existing schedule the new rule overlaps, as the sentence to show.
fn clash(
    rule: &Rule,
    zone: &str,
    existing: &[(Schedule, Rule)],
    now: DateTime<Utc>,
) -> Option<String> {
    let new_zone = windows::zone(zone)?;
    existing.iter().find_map(|(s, r)| {
        let (_, at) = windows::first_clash(rule, r, now)?;
        let their_zone = windows::zone(&s.time_zone)?;
        Some(format!(
            "This overlaps \u{201c}{}\u{201d} on {}. Change the times or remove that schedule first.",
            windows::sentence(r, &s.set_name, &their_zone),
            windows::local_text(at, &new_zone),
        ))
    })
}

/// Adds a schedule to a channel. The set is one of the owner's channel sets (an editor's grant
/// must cover it), and not one staff hid (ADR 0017). Refused when it overlaps another schedule of
/// the channel (`schedule_overlap`, naming it), or past [`MAX_SCHEDULES`]. Applies it at once when
/// its window is running.
pub async fn add(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
    input: &SetScheduleInput,
) -> ApiResult<SetSchedules> {
    let now = Utc::now();
    let (zone, rule, parts) = checked(input, now)?;
    let set_id = parse_id(&input.set_id)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (ch, editor) = channel_for(&mut tx, caller, platform, id, true).await?;
    let set = load_set(&mut tx, set_id).await?;
    if set.kind != SetKind::Channel || set.owner_account_id != Some(ch.account_id) {
        return Err(bad(
            "invalid_active_set",
            "Pick one of the channel's own sets.",
        ));
    }
    if editor
        && !cyex_tv_db::editors::covers_set(&mut tx, ch.account_id, caller.account_id, set.id)
            .await
            .map_err(db_error)?
    {
        return Err(forbidden(
            "You can only schedule sets you have access to. Ask the owner to grant you access to this set.",
        ));
    }
    if set.visibility == SetVisibility::Private {
        return Err(forbidden(
            "Staff hid this set, so a channel can't switch to it.",
        ));
    }
    // Locks the channel first, so two saves can't both pass the overlap check.
    let applied = apply(&mut tx, ch.id, now).await?.ok_or_else(not_found)?;
    if db::count(&mut tx, ch.id).await.map_err(db_error)? >= MAX_SCHEDULES {
        return Err(bad(
            "bad_schedule",
            format!("A channel can have up to {MAX_SCHEDULES} schedules. Remove one first."),
        ));
    }
    if let Some(message) = clash(&rule, zone, &applied.schedules, now) {
        return Err(bad("schedule_overlap", message));
    }
    let new_id = db::insert(
        &mut tx,
        &NewSchedule {
            channel_id: ch.id,
            set_id: set.id,
            kind: parts.kind,
            time_zone: zone,
            starts_at: parts.starts_at,
            ends_at: parts.ends_at,
            days: parts.days,
            start_minute: parts.start_minute,
            end_minute: parts.end_minute,
            created_by: caller.account_id,
        },
    )
    .await
    .map_err(db_error)?;
    let mut after = json!({
        "schedule_id": ids::to_text(new_id),
        "set_id": ids::to_text(set.id),
        "kind": parts.kind,
        "time_zone": zone,
    });
    if editor {
        after["via"] = json!("account_editor");
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            "channel.set_schedule_added",
            "channel",
            &ids::to_text(ch.id),
        )
        .change(None, Some(after))
        .subject(Some(ch.account_id)),
    )
    .await?;
    let applied = apply(&mut tx, ch.id, now).await?.ok_or_else(not_found)?;
    let out = overview(&mut tx, &applied, now).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Removes a schedule. When its window was running, the channel goes back to its normal set now.
pub async fn remove(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
    schedule_id: &str,
) -> ApiResult<SetSchedules> {
    let schedule = ids::from_text(schedule_id.trim()).ok_or_else(not_found)?;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (ch, editor) = channel_for(&mut tx, caller, platform, id, true).await?;
    // The channel's lock first, as every schedule write takes it.
    let now = Utc::now();
    apply(&mut tx, ch.id, now).await?.ok_or_else(not_found)?;
    // An editor of some sets only touches the schedules of those.
    if editor
        && let Some(set) = db::set_of(&mut tx, ch.id, schedule)
            .await
            .map_err(db_error)?
        && !cyex_tv_db::editors::covers_set(&mut tx, ch.account_id, caller.account_id, set)
            .await
            .map_err(db_error)?
    {
        return Err(forbidden(
            "You can only remove schedules of sets you have access to.",
        ));
    }
    db::delete(&mut tx, ch.id, schedule)
        .await
        .map_err(db_error)?;
    let mut before = json!({ "schedule_id": ids::to_text(schedule) });
    if editor {
        before["via"] = json!("account_editor");
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            "channel.set_schedule_removed",
            "channel",
            &ids::to_text(ch.id),
        )
        .change(Some(before), None)
        .subject(Some(ch.account_id)),
    )
    .await?;
    let applied = apply(&mut tx, ch.id, now).await?.ok_or_else(not_found)?;
    let out = overview(&mut tx, &applied, now).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changing schedules is `schedules` alone; `sets` and `channels` only see them (amendment
    /// 2026/12/22).
    #[test]
    fn only_schedules_changes_schedules() {
        use EditorPermission::*;
        let flags = |f: &[EditorPermission]| f.iter().copied().collect::<crate::editors::Flags>();
        assert_eq!(reach(&flags(&[Schedules])), Reach::Write);
        assert_eq!(reach(&flags(&[Channels, Schedules])), Reach::Write);
        assert_eq!(reach(&flags(&[Channels])), Reach::Read);
        assert_eq!(reach(&flags(&[Sets])), Reach::Read);
        assert_eq!(reach(&flags(&[Emotes, Profile, Editors])), Reach::None);
        assert_eq!(reach(&flags(&[])), Reach::None);
    }

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn a_window_switches_and_goes_back_to_the_normal_set() {
        let (main, night, sched) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(9));
        let from = at("2026-12-11T22:00:00Z");
        // The window starts: switch to Night, remember Main.
        let p = plan(Some(main), &State::default(), Some((sched, night, from)));
        assert_eq!(p.switch, Some(Some(night)));
        let running = p.state.unwrap();
        assert_eq!(running.normal_set_id, Some(main));
        // A minute later: nothing to do.
        let p = plan(Some(night), &running, Some((sched, night, from)));
        assert_eq!(
            p,
            Plan {
                switch: None,
                state: None
            }
        );
        // It ends: back to Main.
        let p = plan(Some(night), &running, None);
        assert_eq!(p.switch, Some(Some(main)));
        assert_eq!(p.state, Some(State::default()));
        // No schedules, nothing running: nothing.
        assert_eq!(
            plan(Some(main), &State::default(), None),
            Plan {
                switch: None,
                state: None
            }
        );
    }

    #[test]
    fn a_hand_pick_wins_until_the_next_start() {
        let (main, night, other, sched) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(9),
        );
        let from = at("2026-12-11T22:00:00Z");
        // During the window the owner picks Other by hand: `hand_pick` makes it the normal set.
        let running = State {
            running_id: Some(sched),
            running_from: Some(from),
            normal_set_id: Some(other),
        };
        // The window keeps running: Other stays.
        assert_eq!(
            plan(Some(other), &running, Some((sched, night, from))).switch,
            None
        );
        // The window ends: Other is the normal set already, nothing switches.
        let p = plan(Some(other), &running, None);
        assert_eq!(p.switch, None);
        assert_eq!(p.state, Some(State::default()));
        // The next night starts: Night again, and Other is what it goes back to.
        let next = at("2026-12-12T22:00:00Z");
        let p = plan(Some(other), &State::default(), Some((sched, night, next)));
        assert_eq!(p.switch, Some(Some(night)));
        assert_eq!(p.state.unwrap().normal_set_id, Some(other));
        let _ = main;
    }

    #[test]
    fn back_to_back_windows_keep_the_normal_set() {
        let (main, night, morning) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(4));
        let (a, b) = (Uuid::from_u128(8), Uuid::from_u128(9));
        let running = State {
            running_id: Some(a),
            running_from: Some(at("2026-12-11T22:00:00Z")),
            normal_set_id: Some(main),
        };
        let p = plan(
            Some(night),
            &running,
            Some((b, morning, at("2026-12-12T06:00:00Z"))),
        );
        assert_eq!(p.switch, Some(Some(morning)));
        assert_eq!(p.state.unwrap().normal_set_id, Some(main));
    }

    #[test]
    fn a_removed_running_schedule_goes_back() {
        let (main, night) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let running = State {
            running_id: Some(Uuid::from_u128(9)),
            running_from: Some(at("2026-12-11T22:00:00Z")),
            normal_set_id: Some(main),
        };
        assert_eq!(plan(Some(night), &running, None).switch, Some(Some(main)));
        // Back to no set when the channel had none.
        let none = State {
            normal_set_id: None,
            ..running
        };
        assert_eq!(plan(Some(night), &none, None).switch, Some(None));
    }

    fn input(kind: SetScheduleKind) -> SetScheduleInput {
        SetScheduleInput {
            set_id: "x".into(),
            kind,
            time_zone: "Europe/Berlin".into(),
            starts_at: None,
            ends_at: None,
            days: None,
            start_time: None,
            end_time: None,
        }
    }

    #[test]
    fn input_is_checked() {
        let now = at("2026-12-11T12:00:00Z");
        let mut w = input(SetScheduleKind::Weekly);
        assert_eq!(
            checked(&w, now).unwrap_err().message,
            "Pick at least one day."
        );
        w.days = Some(vec![1, 2, 3, 4, 5, 6, 7]);
        w.start_time = Some("23:00".into());
        w.end_time = Some("23:00".into());
        assert!(checked(&w, now).is_err());
        w.end_time = Some("07:00".into());
        let (_, _, parts) = checked(&w, now).unwrap();
        assert_eq!(parts.days, Some(127));
        assert_eq!(
            (parts.start_minute, parts.end_minute),
            (Some(1380), Some(420))
        );
        w.days = Some(vec![8]);
        assert!(checked(&w, now).is_err());
        w.time_zone = "Nowhere/Land".into();
        assert_eq!(checked(&w, now).unwrap_err().code, "bad_schedule");

        let mut o = input(SetScheduleKind::Once);
        o.starts_at = Some("2026-12-18T18:00".into());
        o.ends_at = Some("2026-12-21T08:00".into());
        let (_, _, parts) = checked(&o, now).unwrap();
        assert_eq!(parts.starts_at, Some(at("2026-12-18T17:00:00Z")));
        o.ends_at = Some("2026-12-18T17:00".into());
        assert!(checked(&o, now).is_err());
        o.ends_at = Some("2027-02-18T18:00".into());
        assert!(checked(&o, now).is_err(), "longer than 31 days");
        o.starts_at = Some("2026-12-01T18:00".into());
        o.ends_at = Some("2026-12-02T18:00".into());
        assert_eq!(
            checked(&o, now).unwrap_err().message,
            "That time is already over."
        );
    }

    #[test]
    fn clash_names_the_other_schedule() {
        let now = at("2026-12-11T12:00:00Z");
        let night = Schedule {
            id: Uuid::from_u128(9),
            channel_id: Uuid::from_u128(1),
            set_id: Uuid::from_u128(2),
            set_name: "Night".into(),
            kind: "weekly".into(),
            time_zone: "Europe/Berlin".into(),
            starts_at: None,
            ends_at: None,
            days: Some(127),
            start_minute: Some(1380),
            end_minute: Some(420),
            created_at: now,
        };
        let existing = rules_of(vec![night]);
        let sub = Rule::Once {
            starts: at("2026-12-18T17:00:00Z"),
            ends: at("2026-12-21T07:00:00Z"),
        };
        assert_eq!(
            clash(&sub, "Europe/Berlin", &existing, now).unwrap(),
            "This overlaps \u{201c}Night, every day 23:00-07:00\u{201d} on 2026/12/18 23:00. Change the times or remove that schedule first."
        );
        let day = Rule::Weekly {
            days: 127,
            start: 420,
            end: 1380,
            zone: windows::zone("Europe/Berlin").unwrap(),
        };
        assert!(clash(&day, "Europe/Berlin", &existing, now).is_none());
    }
}
