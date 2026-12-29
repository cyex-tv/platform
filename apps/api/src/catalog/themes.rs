//! Set themes (ADR 0063, phase 2): one set whose emotes switch to their versions for a season or
//! a theme the owner made, and back. The slots, their names and their count stay the same; only
//! the emote in a slot changes. The set's owner and everyone who may change its emotes manage
//! them. Channel sets only.
//!
//! A theme is on until it is turned off, or until its season is over. An automatic one is turned
//! on and off with the season's dates by the minute loop of every api instance ([`apply_due`]);
//! the set's lock lets one of them switch.

use async_graphql::SimpleObject;
use chrono::{DateTime, NaiveDate, Utc};
use cyex_tv_db::seasonal as seasons_db;
use cyex_tv_db::set_themes::{self as db, Active, Theme};
use cyex_tv_shared::model::{Emote, EmoteState};
use cyex_tv_shared::seasonal::{self as rules, MonthDay, Season};

use super::*;
use crate::seasonal::{emote_views, season_views};
use crate::set_schedules::windows;

/// Themes per set.
pub const THEMES_MAX: usize = 20;
/// Versions suggested per slot.
const SUGGESTED_MAX: usize = 12;

/// One theme of a set.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetTheme {
    pub id: String,
    pub name: String,
    /// The season it is for; null for a theme of the owner's own.
    pub season: Option<Season>,
    /// Turns itself on and off with the season's dates, in `timeZone`.
    pub automatic: bool,
    pub time_zone: String,
    /// How many of the set's emotes it changes.
    pub versions: i32,
    /// The last day (YYYY-MM-DD) of its season, while the season runs now.
    pub running_until: Option<String>,
}

/// A set's themes and the one it shows.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetThemes {
    pub set_id: String,
    /// Oldest first.
    pub themes: Vec<SetTheme>,
    /// The theme the set shows now; null for its normal emotes.
    pub active_id: Option<String>,
    /// The active theme turns itself off when its season is over.
    pub ends_with_season: bool,
}

/// One emote of a set in a theme.
#[derive(SimpleObject, Clone, Debug)]
pub struct SetThemeSlot {
    /// The emote's name in the set.
    pub name: String,
    /// The set's normal emote.
    pub emote: Emote,
    /// What the theme shows instead; null: the normal emote.
    pub version: Option<Emote>,
    /// Approved seasonal versions of the emote: for the theme's season, or for any season in a
    /// theme of the owner's own.
    pub suggestions: Vec<Emote>,
}

/// A season's default window and the dates set for single years.
type Dates = (
    Option<(MonthDay, MonthDay)>,
    Vec<(i32, NaiveDate, NaiveDate)>,
);

/// The windows of the seasons asked for.
struct Windows(HashMap<Uuid, Dates>);

impl Windows {
    async fn load(conn: &mut PgConnection, themes: &[Theme]) -> ApiResult<Self> {
        let ids: Vec<Uuid> = themes.iter().filter_map(|t| t.season_id).collect();
        let rows = seasons_db::seasons_by_ids(&mut *conn, &ids)
            .await
            .map_err(db_error)?;
        let years = seasons_db::years_of(conn, &ids).await.map_err(db_error)?;
        Ok(Self(
            rows.into_iter()
                .map(|s| {
                    let day = |v: Option<i16>| v.and_then(MonthDay::from_stored);
                    let own = years
                        .iter()
                        .filter(|y| y.season_id == s.id)
                        .map(|y| (y.year, y.starts_on, y.ends_on))
                        .collect();
                    (s.id, (day(s.default_start).zip(day(s.default_end)), own))
                })
                .collect(),
        ))
    }

    /// The last day of the theme's season, while it runs at `now` in the theme's zone.
    fn until(&self, theme: &Theme, now: DateTime<Utc>) -> Option<NaiveDate> {
        let (default, years) = self.0.get(&theme.season_id?)?;
        rules::running_until(*default, years, today(theme, now)?)
    }
}

fn today(theme: &Theme, now: DateTime<Utc>) -> Option<NaiveDate> {
    windows::today(&windows::zone(&theme.time_zone)?, now)
}

/// What the minute loop does with one theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    On,
    Off,
    Stay,
}

/// - On by its schedule and the season is over: off.
/// - Automatic, its season runs, the set shows no other theme, and nobody turned it off during
///   this window (`skip_until`): on.
fn step(
    theme: &Theme,
    active: Option<Active>,
    until: Option<NaiveDate>,
    today: Option<NaiveDate>,
) -> Step {
    match active {
        Some(a) if a.theme_id == theme.id && a.scheduled && until.is_none() => Step::Off,
        None if theme.automatic
            && until.is_some()
            && theme
                .skip_until
                .is_none_or(|skip| today.is_some_and(|t| t > skip)) =>
        {
            Step::On
        }
        _ => Step::Stay,
    }
}

fn invalid(message: &str) -> ApiError {
    bad("bad_theme", message)
}

fn theme_name(raw: &str) -> ApiResult<String> {
    rules::clean_name(raw).ok_or_else(|| invalid("A theme name is 1 to 50 characters."))
}

fn taken(err: DbError) -> ApiError {
    match err {
        DbError::NameTaken => conflict(
            "theme_exists",
            "This set has a theme with that name or season already.",
        ),
        other => db_error(other),
    }
}

/// Counts one change to a set's themes: each can rewrite the whole set.
fn limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    state
        .limits
        .set_themes
        .check(&ids::to_text(caller.account_id))
        .map_err(|wait| rate_limited_in("Too many theme changes. Try again in a minute.", wait))
}

/// The set, locked for its other writers, and how the caller may change its emotes.
async fn open(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
) -> ApiResult<(Set, Grant)> {
    db::lock(&mut *conn, id).await.map_err(db_error)?;
    let set = load_set(&mut *conn, id).await?;
    let grant = edit_grant_entries(state, conn, caller, &set, EditorPermission::Emotes).await?;
    if set.kind != SetKind::Channel {
        return Err(conflict(
            "invalid_set_kind",
            "Only channel sets have themes.",
        ));
    }
    Ok((set, grant))
}

/// [`open`] for a theme: the set is locked before the theme is read again.
async fn open_theme(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    raw: &str,
) -> ApiResult<(Set, Grant, Theme)> {
    let id = parse_id(raw)?;
    let found = |t: Option<Theme>| t.ok_or_else(not_found);
    let set_id = found(db::get(&mut *conn, id).await.map_err(db_error)?)?.set_id;
    let (set, grant) = open(state, &mut *conn, caller, set_id).await?;
    let theme = found(db::get(conn, id).await.map_err(db_error)?)?;
    Ok((set, grant, theme))
}

/// Tells clients to fetch the set again: a theme or a restore changes many emotes at once, so it is
/// one event (`channel.active_set_changed`, as if another set became active; `personal.updated`
/// for a personal set) rather than two per emote.
pub(super) async fn publish_switched(conn: &mut PgConnection, set: &Set) -> ApiResult<()> {
    let topics = helpers::set_topics(&mut *conn, set).await?;
    if topics.is_empty() {
        return Ok(());
    }
    let event_type = if set.kind == SetKind::Personal {
        EventType::PersonalUpdated
    } else {
        EventType::ChannelActiveSetChanged
    };
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type,
            topics,
            set_id: Some(set.id),
            payload: json!({ "set_id": ids::to_text(set.id) }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

async fn switch(
    conn: &mut PgConnection,
    set: &Set,
    theme: Option<Uuid>,
    scheduled: bool,
) -> ApiResult<()> {
    let changed = db::apply(&mut *conn, set.id, theme, scheduled)
        .await
        .map_err(db_error)?;
    if changed > 0 {
        publish_switched(conn, set).await?;
    }
    Ok(())
}

/// Shows a changed slot of the theme that is on, with the events of an ordinary replacement.
async fn show_slot(
    conn: &mut PgConnection,
    set: &Set,
    active: Active,
    slot: &str,
) -> ApiResult<()> {
    let before = reads::member(&mut *conn, set.id, slot)
        .await
        .map_err(db_error)?;
    db::apply(&mut *conn, set.id, Some(active.theme_id), active.scheduled)
        .await
        .map_err(db_error)?;
    let after = reads::member(&mut *conn, set.id, slot)
        .await
        .map_err(db_error)?;
    let (Some(before), Some(after)) = (before, after) else {
        return Ok(());
    };
    if before.emote_id != after.emote_id {
        for (event, emote) in [
            (EventType::SetEmoteRemoved, before.emote_id),
            (EventType::SetEmoteAdded, after.emote_id),
        ] {
            publish_member_event(&mut *conn, set, event, emote, Some(slot)).await?;
        }
    }
    Ok(())
}

/// Puts the set's normal emotes back for a write that works on them (a restore). Give what it
/// returns to [`resume`].
pub(super) async fn pause(conn: &mut PgConnection, set_id: Uuid) -> ApiResult<Option<Active>> {
    let active = db::active(&mut *conn, set_id).await.map_err(db_error)?;
    if active.is_some() {
        db::apply(conn, set_id, None, false)
            .await
            .map_err(db_error)?;
    }
    Ok(active)
}

/// Shows the theme that was on before [`pause`] again. The write tells clients itself
/// ([`publish_switched`]).
pub(super) async fn resume(
    conn: &mut PgConnection,
    set_id: Uuid,
    active: Option<Active>,
) -> ApiResult<()> {
    if let Some(a) = active {
        db::apply(conn, set_id, Some(a.theme_id), a.scheduled)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// How to add an emote that is a version of the theme the set shows.
pub(super) struct AsVersion {
    pub theme: Theme,
    pub active: Active,
    /// The emote it is a version of, which the set keeps when the theme is off.
    pub original: Uuid,
    pub original_name: String,
    pub version_name: String,
    /// The names the original has in the set already.
    pub slots: Vec<String>,
}

/// Whether adding `emote` to `set` adds a version: a theme is on, and the emote is an approved
/// version (for the theme's season; for any season in a theme of the owner's own) of an emote.
/// The original already in the set is taken before the one the version was made for.
pub(super) async fn as_version(
    conn: &mut PgConnection,
    set: &Set,
    emote: Uuid,
) -> ApiResult<Option<AsVersion>> {
    if set.kind != SetKind::Channel {
        return Ok(None);
    }
    db::lock(&mut *conn, set.id).await.map_err(db_error)?;
    let Some(active) = db::active(&mut *conn, set.id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let Some(theme) = db::get(&mut *conn, active.theme_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let links = seasons_db::served_originals(&mut *conn, emote)
        .await
        .map_err(db_error)?;
    let Some(link) = links
        .iter()
        .find(|l| theme.season_id.is_none_or(|s| s == l.season_id))
    else {
        return Ok(None);
    };
    let mut original = link.emote_id;
    if let Some(family) = seasons_db::family_of(&mut *conn, original)
        .await
        .map_err(db_error)?
    {
        let copies = seasons_db::members(&mut *conn, family)
            .await
            .map_err(db_error)?;
        if let Some(held) = db::first_held(&mut *conn, set.id, &copies)
            .await
            .map_err(db_error)?
        {
            original = held;
        }
    }
    if original == emote {
        return Ok(None);
    }
    let slots = db::slots(&mut *conn, set.id, theme.id, Some(original))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|s| s.name)
        .collect();
    let (Some(row), Some(version)) = (
        emotes::get(&mut *conn, original).await.map_err(db_error)?,
        emotes::get(conn, emote).await.map_err(db_error)?,
    ) else {
        return Ok(None);
    };
    Ok(Some(AsVersion {
        theme,
        active,
        original,
        original_name: row.name,
        version_name: version.name,
        slots,
    }))
}

/// Shows `version` in `slot` in the theme that is on.
pub(super) async fn pick_active(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    of: &AsVersion,
    slot: &str,
    version: Uuid,
) -> ApiResult<()> {
    db::pick(
        &mut *conn,
        &of.theme,
        slot,
        Some(version),
        caller.account_id,
    )
    .await
    .map_err(db_error)?;
    show_slot(conn, set, of.active, slot).await
}

async fn build(conn: &mut PgConnection, set_id: Uuid) -> ApiResult<SetThemes> {
    let rows = db::list(&mut *conn, set_id).await.map_err(db_error)?;
    let active = db::active(&mut *conn, set_id).await.map_err(db_error)?;
    let counts: HashMap<Uuid, i64> = db::counts(&mut *conn, set_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let season_ids: Vec<Uuid> = rows.iter().filter_map(|t| t.season_id).collect();
    let season_rows = seasons_db::seasons_by_ids(&mut *conn, &season_ids)
        .await
        .map_err(db_error)?;
    let seasons: HashMap<Uuid, Season> = season_rows
        .iter()
        .map(|s| s.id)
        .zip(season_views(&mut *conn, &season_rows).await?)
        .collect();
    let windows = Windows::load(conn, &rows).await?;
    let now = Utc::now();
    Ok(SetThemes {
        set_id: ids::to_text(set_id),
        active_id: active.map(|a| ids::to_text(a.theme_id)),
        ends_with_season: active.is_some_and(|a| a.scheduled),
        themes: rows
            .into_iter()
            .map(|t| SetTheme {
                id: ids::to_text(t.id),
                season: t.season_id.and_then(|s| seasons.get(&s).cloned()),
                versions: counts
                    .get(&t.id)
                    .map_or(0, |&n| i32::try_from(n).unwrap_or(i32::MAX)),
                running_until: windows
                    .until(&t, now)
                    .map(|d| d.format("%Y-%m-%d").to_string()),
                automatic: t.automatic,
                time_zone: t.time_zone,
                name: t.name,
            })
            .collect(),
    })
}

/// `setThemes`.
pub async fn read(state: &AppState, caller: &Caller, set_id: &str) -> ApiResult<SetThemes> {
    let id = parse_id(set_id)?;
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, id).await?;
    edit_grant_entries(state, &mut conn, caller, &set, EditorPermission::Emotes).await?;
    build(&mut conn, id).await
}

/// `setThemeSlots`: the slots the theme changes or has a suggestion for, by name.
pub async fn slots(
    state: &AppState,
    caller: &Caller,
    theme_id: &str,
) -> ApiResult<Vec<SetThemeSlot>> {
    let id = parse_id(theme_id)?;
    let mut conn = conn(state).await?;
    let theme = db::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let set = load_set(&mut conn, theme.set_id).await?;
    edit_grant_entries(state, &mut conn, caller, &set, EditorPermission::Emotes).await?;
    let mut suggested: HashMap<String, Vec<Uuid>> = HashMap::new();
    for (name, version) in seasons_db::served_in_set(&mut conn, set.id, theme.season_id)
        .await
        .map_err(db_error)?
    {
        let list = suggested.entry(name).or_default();
        if list.len() < SUGGESTED_MAX && !list.contains(&version) {
            list.push(version);
        }
    }
    let rows: Vec<db::Slot> = db::slots(&mut conn, set.id, theme.id, None)
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(|s| s.version.is_some() || suggested.contains_key(&s.name))
        .collect();
    let wanted: Vec<Uuid> = rows
        .iter()
        .flat_map(|s| std::iter::once(s.normal).chain(s.version))
        .chain(suggested.values().flatten().copied())
        .collect();
    let emotes = emote_views(state, &mut conn, &wanted).await?;
    Ok(rows
        .into_iter()
        .filter_map(|s| {
            Some(SetThemeSlot {
                emote: emotes.get(&s.normal)?.clone(),
                version: s.version.and_then(|v| emotes.get(&v).cloned()),
                suggestions: suggested
                    .get(&s.name)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| emotes.get(v).cloned())
                    .collect(),
                name: s.name,
            })
        })
        .collect())
}

/// Gives every slot without a pick the first approved version there is for the theme's season.
async fn fill(conn: &mut PgConnection, theme: &Theme, by: Uuid) -> ApiResult<()> {
    let Some(season) = theme.season_id else {
        return Ok(());
    };
    let mut seen = HashSet::new();
    let (names, versions): (Vec<String>, Vec<Uuid>) =
        seasons_db::served_in_set(&mut *conn, theme.set_id, Some(season))
            .await
            .map_err(db_error)?
            .into_iter()
            .filter(|(name, _)| seen.insert(name.clone()))
            .unzip();
    db::pick_missing(conn, theme, &names, &versions, by)
        .await
        .map_err(db_error)
}

/// `createSetTheme`: for a season (its approved versions are picked right away) or one with a
/// name of your own, which starts empty.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    season: Option<&str>,
    name: Option<&str>,
) -> ApiResult<SetThemes> {
    let set_id = parse_id(set_id)?;
    let name = name.map(theme_name).transpose()?;
    limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (set, grant) = open(state, &mut tx, caller, set_id).await?;
    let (season_id, name) = match (season, name) {
        (Some(key), None) => {
            let s = seasons_db::season_by_key(&mut tx, key.trim())
                .await
                .map_err(db_error)?
                .filter(|s| s.retired_at.is_none())
                .ok_or_else(rules::errors::unknown_season)?;
            (Some(s.id), s.name)
        }
        (None, Some(name)) => (None, name),
        _ => return Err(invalid("Give a season or a name for the theme.")),
    };
    if db::list(&mut tx, set_id).await.map_err(db_error)?.len() >= THEMES_MAX {
        return Err(conflict("too_many_themes", "A set takes up to 20 themes."));
    }
    let theme = db::create(&mut tx, set_id, season_id, &name, caller.account_id)
        .await
        .map_err(taken)?;
    fill(&mut tx, &theme, caller.account_id).await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.theme_created",
        &set,
        None,
        Some(json!({ "theme": name })),
    )
    .await?;
    let out = build(&mut tx, set_id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// `updateSetTheme`: its name, whether it follows its season's dates, and the zone they are in.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    name: Option<&str>,
    automatic: Option<bool>,
    time_zone: Option<&str>,
) -> ApiResult<SetThemes> {
    let name = name.map(theme_name).transpose()?;
    let time_zone = time_zone.map(str::trim);
    if time_zone.is_some_and(|z| windows::zone(z).is_none()) {
        return Err(invalid("That time zone isn't known."));
    }
    limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (set, grant, before) = open_theme(state, &mut tx, caller, id).await?;
    if automatic == Some(true) && before.season_id.is_none() {
        return Err(invalid("Only a season's theme can follow its dates."));
    }
    let after = db::update(&mut tx, before.id, name.as_deref(), automatic, time_zone)
        .await
        .map_err(taken)?;
    run(&mut tx, &set, &after, Utc::now()).await?;
    let facts =
        |t: &Theme| json!({ "theme": t.name, "automatic": t.automatic, "time_zone": t.time_zone });
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.theme_updated",
        &set,
        Some(facts(&before)),
        Some(facts(&after)),
    )
    .await?;
    let out = build(&mut tx, set.id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// `deleteSetTheme`. A theme that is on is turned off first.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<SetThemes> {
    limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (set, grant, theme) = open_theme(state, &mut tx, caller, id).await?;
    let active = db::active(&mut tx, set.id).await.map_err(db_error)?;
    if active.is_some_and(|a| a.theme_id == theme.id) {
        switch(&mut tx, &set, None, false).await?;
    }
    db::delete(&mut tx, theme.id).await.map_err(db_error)?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.theme_deleted",
        &set,
        Some(json!({ "theme": theme.name })),
        None,
    )
    .await?;
    let out = build(&mut tx, set.id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// `switchSetTheme`: shows a theme, or with none the set's normal emotes. `until_season_ends`
/// turns it off by itself when its season, which must run now, is over.
pub async fn switch_theme(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    theme_id: Option<&str>,
    until_season_ends: bool,
) -> ApiResult<SetThemes> {
    let set_id = parse_id(set_id)?;
    let theme_id = theme_id.map(parse_id).transpose()?;
    limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (set, grant) = open(state, &mut tx, caller, set_id).await?;
    let themes = db::list(&mut tx, set_id).await.map_err(db_error)?;
    let named = |id: Option<Uuid>| id.and_then(|id| themes.iter().find(|t| t.id == id));
    let next = named(theme_id);
    if theme_id.is_some() && next.is_none() {
        return Err(not_found());
    }
    let windows = Windows::load(&mut tx, &themes).await?;
    let now = Utc::now();
    if until_season_ends && next.is_none_or(|t| windows.until(t, now).is_none()) {
        return Err(conflict(
            "season_not_running",
            "That theme's season isn't running now.",
        ));
    }
    let before = db::active(&mut tx, set_id).await.map_err(db_error)?;
    // Automatic themes whose season runs were passed over by hand: not again this season.
    for t in themes.iter().filter(|t| t.automatic) {
        let skip = if Some(t.id) == theme_id {
            None
        } else {
            windows.until(t, now)
        };
        if skip != t.skip_until {
            db::skip_until(&mut tx, t.id, skip)
                .await
                .map_err(db_error)?;
        }
    }
    switch(&mut tx, &set, theme_id, until_season_ends).await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.theme_switched",
        &set,
        Some(json!({ "theme": named(before.map(|a| a.theme_id)).map(|t| &t.name) })),
        Some(json!({ "theme": next.map(|t| &t.name) })),
    )
    .await?;
    let out = build(&mut tx, set_id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// `pickSetThemeVersion`: the emote a theme shows in one slot; none goes back to the normal one.
/// Any emote the caller could add to the set.
pub async fn pick(
    state: &AppState,
    caller: &Caller,
    theme_id: &str,
    slot: &str,
    emote_id: Option<&str>,
) -> ApiResult<SetThemes> {
    let version = emote_id.map(parse_id).transpose()?;
    limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (set, grant, theme) = open_theme(state, &mut tx, caller, theme_id).await?;
    if let Some(version) = version {
        member_writes::check_add(&mut tx, caller, &set, grant, version).await?;
        let usable = emotes::get(&mut tx, version)
            .await
            .map_err(db_error)?
            .is_some_and(|e| match e.state {
                EmoteState::Approved => true,
                // As for any member of a channel set (ADR 0092).
                EmoteState::Pending => !e.private || e.owner_account_id == set.owner_account_id,
                EmoteState::Rejected | EmoteState::TakenDown => false,
            });
        if !usable {
            return Err(db_error(DbError::EmoteUnavailable));
        }
    }
    db::pick(&mut tx, &theme, slot, version, caller.account_id)
        .await
        .map_err(db_error)?;
    if let Some(active) = db::active(&mut tx, set.id)
        .await
        .map_err(db_error)?
        .filter(|a| a.theme_id == theme.id)
    {
        show_slot(&mut tx, &set, active, slot).await?;
    }
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.theme_picked",
        &set,
        None,
        Some(json!({
            "theme": theme.name,
            "name": slot,
            "emote_id": version.map(ids::to_text),
        })),
    )
    .await?;
    let out = build(&mut tx, set.id).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Turns `theme` on or off if its season says so now. The caller holds the set's lock.
async fn run(
    conn: &mut PgConnection,
    set: &Set,
    theme: &Theme,
    now: DateTime<Utc>,
) -> ApiResult<bool> {
    let windows = Windows::load(&mut *conn, std::slice::from_ref(theme)).await?;
    let active = db::active(&mut *conn, set.id).await.map_err(db_error)?;
    match step(theme, active, windows.until(theme, now), today(theme, now)) {
        Step::Stay => return Ok(false),
        Step::On => switch(conn, set, Some(theme.id), true).await?,
        Step::Off => switch(conn, set, None, false).await?,
    }
    Ok(true)
}

/// Turns automatic themes on and off with their seasons. How many sets switched.
pub async fn apply_due(state: &AppState) -> ApiResult<usize> {
    let mut conn = conn(state).await?;
    let now = Utc::now();
    let due = db::due(&mut conn).await.map_err(db_error)?;
    let themes: Vec<Theme> = due.iter().map(|d| d.theme.clone()).collect();
    let windows = Windows::load(&mut conn, &themes).await?;
    let mut switched = 0;
    for d in due {
        let active = d.active_id.map(|theme_id| Active {
            theme_id,
            scheduled: d.scheduled,
        });
        let t = &d.theme;
        if step(t, active, windows.until(t, now), today(t, now)) == Step::Stay {
            continue;
        }
        match due_one(&mut conn, t, now).await {
            Ok(done) => switched += usize::from(done),
            Err(err) => {
                tracing::warn!(set = %ids::to_text(t.set_id), error = %err.message, "applying a set theme failed");
            }
        }
    }
    Ok(switched)
}

/// One theme of [`apply_due`], looked at again under the set's lock.
async fn due_one(conn: &mut PgConnection, theme: &Theme, now: DateTime<Utc>) -> ApiResult<bool> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock(&mut tx, theme.set_id).await.map_err(db_error)?;
    let Some(theme) = db::get(&mut tx, theme.id).await.map_err(db_error)? else {
        return Ok(false);
    };
    let set = load_set(&mut tx, theme.set_id).await?;
    let done = run(&mut tx, &set, &theme, now).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(raw: &str) -> Option<NaiveDate> {
        rules::parse_date(raw)
    }

    fn theme(automatic: bool, skip: Option<NaiveDate>) -> Theme {
        Theme {
            id: Uuid::from_u128(1),
            set_id: Uuid::from_u128(2),
            season_id: Some(Uuid::from_u128(3)),
            name: "Christmas".into(),
            automatic,
            time_zone: "UTC".into(),
            skip_until: skip,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn a_season_turns_its_theme_on_and_off() {
        let on = |scheduled| {
            Some(Active {
                theme_id: Uuid::from_u128(1),
                scheduled,
            })
        };
        let (end, now) = (day("2026-12-31"), day("2026-12-24"));
        let auto = theme(true, None);
        assert_eq!(step(&auto, None, end, now), Step::On);
        assert_eq!(step(&auto, None, None, now), Step::Stay);
        assert_eq!(step(&auto, on(true), end, now), Step::Stay);
        assert_eq!(step(&auto, on(true), None, now), Step::Off);
        // Turned on by hand: it stays on.
        assert_eq!(step(&auto, on(false), None, now), Step::Stay);
        assert_eq!(step(&theme(false, None), None, end, now), Step::Stay);
        // Another theme is on: left alone.
        let other = Some(Active {
            theme_id: Uuid::from_u128(9),
            scheduled: true,
        });
        assert_eq!(step(&auto, other, end, now), Step::Stay);
        // Turned off by hand this season: on again next season.
        let skipped = theme(true, end);
        assert_eq!(step(&skipped, None, end, now), Step::Stay);
        assert_eq!(
            step(&skipped, None, day("2027-12-31"), day("2027-12-01")),
            Step::On
        );
    }
}
