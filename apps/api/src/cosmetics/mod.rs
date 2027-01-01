//! Chat cosmetics (ADR 0015): the badge and paint catalog, who owns what, and what each account
//! shows. Shared by GraphQL and the REST routes.
//!
//! - `cosmetics.manage`: upload pictures, create, change and delete badges and paints.
//! - `cosmetics.grant`: grant and revoke, read entitlements.
//! - An account picks what it shows from what it owns; its account editors with `profile` may
//!   pick for it (ADR 0014). Editors never grant.
//!
//! Every staff write is audited in its transaction. Catalog changes publish `cosmetic.*` on the
//! `cosmetics` topic; a changed selection publishes `user.cosmetics_updated` on the account's
//! user topics (ADR 0005).

pub mod fonts;

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use axum::http::StatusCode;
use bytes::Bytes;
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics::{self as db, Image, Losing, NewImage, PaintFields, TakenBack};
use cyex_tv_db::{accounts, ids, jobs, outbox, reads, subscriptions};
use cyex_tv_media::Limits;
use cyex_tv_media::config::MediaKind;
use cyex_tv_media::encode::Profile;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AllCosmetics, Badge, BadgeSiteName, CosmeticCatalog, CosmeticCollection,
    CosmeticCount, CosmeticCounts, CosmeticImage, CosmeticKind, CreateBadge, EmoteFile,
    Entitlement, EntitlementPage, EntitlementSource, EventType, GrantCosmetic, ImageFormat,
    OwnedCosmetics, Paint, PaintInput, PaintKind, PaintShadow, PaintShape, PaintStop, Platform,
    UpdateBadge, UserCosmetics,
};
use cyex_tv_shared::{permissions, text};
use cyex_tv_storage::{Put, cosmetic_original_key, cosmetic_prefix, sigv4};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::require_any;
use crate::catalog::{LOOKUP_LIMIT, db_error, forbidden, not_found, parse_id};
use crate::check_process::Sizes;
use crate::editors::has_flag;
use crate::errors::{self, Audit, record_audit};
use crate::errors::{bad, conflict, limited_as, sqlx_error};
use crate::limits::AccountLimit;
use crate::paging::Paged;
use crate::short_cache::ShortCache;
use crate::state::AppState;
use crate::upload::media_error;
use crate::views::time;

/// The job the worker makes a picture's files with.
pub const TRANSCODE_JOB: &str = "cosmetic.transcode";
/// Badge pictures must be square and at least this many px (4x of 18 px).
pub const BADGE_MIN_SIDE: u32 = 72;
/// Paint pictures must be at least this tall (1x).
pub const PAINT_MIN_HEIGHT: u32 = 64;
/// Paint pictures are at most this many times as wide as they are tall.
pub const PAINT_MAX_ASPECT: u32 = 8;
pub const NAME_MAX: usize = 32;
pub const TOOLTIP_MAX: usize = 64;
pub const REASON_MAX: usize = 500;
pub const STOPS_MIN: usize = 2;
pub const STOPS_MAX: usize = 10;
pub const SHADOWS_MAX: usize = 4;
/// Shadow offsets and radius, in px.
pub const SHADOW_OFFSET_MAX: f64 = 16.0;
pub const SHADOW_RADIUS_MAX: f64 = 16.0;

// Errors

/// Cosmetics writes per account (ADR 0015). Staff's own, which give things away or cost work: one
/// count, whatever they are made with.
pub(crate) fn rate_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited_by(state, caller, &ids::to_text(caller.account_id))
}

/// Choosing what to show: apps and tokens count apart from the website, so they can't use up the
/// person's own.
fn choice_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited_by(state, caller, &caller.quota_key())
}

fn limited_by(state: &AppState, caller: &Caller, key: &str) -> ApiResult<()> {
    limited_as(
        state,
        AccountLimit::Cosmetics,
        key,
        caller.account_id,
        "Too many cosmetics changes. Try again in a while.",
    )
}

// The paint generator history (admin paint studio)

/// The most entries one account's generator history keeps.
pub const STUDIO_HISTORY_MAX_ENTRIES: usize = 200;
/// The most JSON text one account's generator history takes.
pub const STUDIO_HISTORY_MAX_BYTES: usize = 256 * 1024;

/// Checks a generator history sent by the studio: a JSON array of up to
/// [`STUDIO_HISTORY_MAX_ENTRIES`] objects in at most [`STUDIO_HISTORY_MAX_BYTES`] of text. What
/// each entry holds is the studio's business; the API only keeps it.
pub fn check_studio_history(text: &str) -> ApiResult<Value> {
    let bad_history = || {
        bad(
            "bad_studio_history",
            format!(
                "The generator history must be a list of up to {STUDIO_HISTORY_MAX_ENTRIES} paints in {} KB.",
                STUDIO_HISTORY_MAX_BYTES / 1024
            ),
        )
    };
    if text.len() > STUDIO_HISTORY_MAX_BYTES {
        return Err(bad_history());
    }
    let value: Value = serde_json::from_str(text).map_err(|_| bad_history())?;
    match value.as_array() {
        Some(list)
            if list.len() <= STUDIO_HISTORY_MAX_ENTRIES && list.iter().all(Value::is_object) =>
        {
            Ok(value)
        }
        _ => Err(bad_history()),
    }
}

const BADGES: &[&str] = &[permissions::COSMETICS_MANAGE, permissions::COSMETICS_BADGES];
const PAINTS: &[&str] = &[permissions::COSMETICS_MANAGE, permissions::COSMETICS_PAINTS];
/// Who makes badges or paints: enough to look at a picture, or to start before the kind is known.
pub(crate) const ANY_KIND: &[&str] = &[
    permissions::COSMETICS_MANAGE,
    permissions::COSMETICS_BADGES,
    permissions::COSMETICS_PAINTS,
];

/// Who may create and change cosmetics of `kind`: `cosmetics.manage`, or the kind's own.
pub(crate) fn managers(kind: CosmeticKind) -> &'static [&'static str] {
    match kind {
        CosmeticKind::Badge => BADGES,
        CosmeticKind::Paint => PAINTS,
    }
}

/// Your paint generator history as JSON text (`[]` when there is none yet). Needs
/// `cosmetics.manage`.
pub async fn studio_history(state: &AppState, caller: &Caller) -> ApiResult<String> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, PAINTS).await?;
    let entries = db::studio_history(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    Ok(entries.map_or_else(|| "[]".to_owned(), |v| v.to_string()))
}

/// Replaces your paint generator history. Needs `cosmetics.manage`. Not audited: it is a
/// scratch list that only its owner sees, and nothing on the site changes.
pub async fn save_studio_history(state: &AppState, caller: &Caller, text: &str) -> ApiResult<bool> {
    let entries = check_studio_history(text)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, PAINTS).await?;
    db::set_studio_history(&mut conn, caller.account_id, &entries)
        .await
        .map_err(db_error)?;
    Ok(true)
}

// Checks on input (pure, unit-tested below)

/// Badge and paint names: 1 to 32 characters after trimming, nothing hidden or controlling.
pub fn clean_cosmetic_name(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > NAME_MAX || text::has_unsafe(name, false) {
        return Err(bad("bad_name", "Names must be 1 to 32 characters."));
    }
    Ok(name.to_owned())
}

pub fn tooltip(raw: &str) -> ApiResult<String> {
    let tip = raw.trim();
    let len = tip.chars().count();
    if len == 0 || len > TOOLTIP_MAX || text::has_unsafe(tip, false) {
        return Err(bad("bad_tooltip", "Tooltips must be 1 to 64 characters."));
    }
    Ok(tip.to_owned())
}

/// A badge's tooltip, or its name when none is given (tooltips are optional).
pub fn tooltip_or(raw: Option<&str>, name: &str) -> ApiResult<String> {
    match raw.map(str::trim).filter(|t| !t.is_empty()) {
        Some(tip) => tooltip(tip),
        None => Ok(name.to_owned()),
    }
}

/// Grant reasons: 1 to 500 characters; new lines allowed.
pub fn reason(raw: &str) -> ApiResult<String> {
    let r = raw.trim();
    let len = r.chars().count();
    if len == 0 || len > REASON_MAX || text::has_unsafe(r, true) {
        return Err(bad(
            "bad_reason",
            "Enter a reason between 1 and 500 characters.",
        ));
    }
    Ok(r.to_owned())
}

/// An optional grant or revoke reason: blank or absent is `None`, else as `reason`.
pub fn optional_reason(raw: Option<&str>) -> ApiResult<Option<String>> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(reason)
        .transpose()
}

/// `#RRGGBB` or `#RRGGBBAA`, stored upper case.
pub fn color(raw: &str) -> ApiResult<String> {
    let c = raw.trim();
    let hex = c.strip_prefix('#').unwrap_or("");
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad(
            "bad_color",
            format!("{c:?} is not a color. Use #RRGGBB or #RRGGBBAA."),
        ));
    }
    Ok(format!("#{}", hex.to_ascii_uppercase()))
}

pub fn stops(raw: &[PaintStop]) -> ApiResult<Vec<PaintStop>> {
    if raw.len() < STOPS_MIN || raw.len() > STOPS_MAX {
        return Err(bad("bad_stops", "Gradients must have 2 to 10 stops."));
    }
    let mut last = 0.0_f64;
    let mut out = Vec::with_capacity(raw.len());
    for stop in raw {
        if !stop.at.is_finite() || !(0.0..=1.0).contains(&stop.at) || stop.at < last {
            return Err(bad(
                "bad_stops",
                "Gradient stops must be between 0 and 1, in non-decreasing order.",
            ));
        }
        last = stop.at;
        out.push(PaintStop {
            at: stop.at,
            color: color(&stop.color)?,
        });
    }
    Ok(out)
}

pub fn shadows(raw: &[PaintShadow]) -> ApiResult<Vec<PaintShadow>> {
    if raw.len() > SHADOWS_MAX {
        return Err(bad("bad_shadows", "A paint can have up to 4 shadows."));
    }
    raw.iter()
        .map(|s| {
            let offset_ok = |v: f64| v.is_finite() && v.abs() <= SHADOW_OFFSET_MAX;
            if !offset_ok(s.x)
                || !offset_ok(s.y)
                || !s.radius.is_finite()
                || !(0.0..=SHADOW_RADIUS_MAX).contains(&s.radius)
            {
                return Err(bad(
                    "bad_shadows",
                    "Shadow offsets must be -16 to 16 px, and radius 0 to 16 px.",
                ));
            }
            Ok(PaintShadow {
                x: s.x,
                y: s.y,
                radius: s.radius,
                color: color(&s.color)?,
            })
        })
        .collect()
}

/// A paint's fields, checked: everything but the image, whose readiness needs the database.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedPaint {
    pub name: String,
    pub kind: PaintKind,
    pub angle: u16,
    pub repeat: bool,
    pub shape: PaintShape,
    pub color: Option<String>,
    pub stops: Vec<PaintStop>,
    pub shadows: Vec<PaintShadow>,
    pub image_id: Option<Uuid>,
}

pub fn paint_input(input: &PaintInput) -> ApiResult<CheckedPaint> {
    let name = clean_cosmetic_name(&input.name)?;
    let angle = input.angle.unwrap_or(90);
    if angle > 360 {
        return Err(bad("bad_angle", "Angle must be between 0 and 360 degrees."));
    }
    let fallback = match input.color.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(c) => Some(color(c)?),
    };
    let image = input
        .image_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (stops, image_id) = match input.kind {
        PaintKind::LinearGradient | PaintKind::RadialGradient => {
            if image.is_some() {
                return Err(bad("bad_image", "Only IMAGE paints accept an image."));
            }
            (stops(&input.stops)?, None)
        }
        PaintKind::Image => {
            if !input.stops.is_empty() {
                return Err(bad("bad_stops", "IMAGE paints take no stops."));
            }
            let raw = image.ok_or_else(|| bad("bad_image", "IMAGE paints need an imageId."))?;
            (Vec::new(), Some(parse_id(raw)?))
        }
    };
    Ok(CheckedPaint {
        name,
        kind: input.kind,
        angle,
        repeat: input.repeat.unwrap_or(false),
        shape: input.shape.unwrap_or_default(),
        color: fallback,
        stops,
        shadows: shadows(&input.shadows)?,
        image_id,
    })
}

/// The limits a kind of picture is checked under, the same the worker decodes it with: badges
/// and paints the same file rules (PNG, APNG, JPEG, WebP, GIF or AVIF; animated at most 500 frames,
/// 10 seconds and 131 MP of frames, ADR 0058); a badge up to 24 MB and 2048 px a
/// side, a paint up to 8 MB and 4096 px.
pub fn picture_limits(kind: CosmeticKind) -> Limits {
    match kind {
        CosmeticKind::Badge => Limits::badge(),
        CosmeticKind::Paint => Limits::paint(),
    }
}

/// The limits `limits`' account uploads a `kind` of picture under: the configured ones with its
/// roles' overrides.
pub fn picture_limits_for(kind: CosmeticKind, limits: &crate::limits::AccountLimits) -> Limits {
    limits.media(match kind {
        CosmeticKind::Badge => MediaKind::Badge,
        CosmeticKind::Paint => MediaKind::Paint,
    })
}

/// `stored` (what an image was made under) widened to cover `l`: a picture uploaded again by
/// someone with bigger limits keeps the bigger ones, so making it again never fails.
fn widen(stored: Option<&Value>, l: &Limits) -> Value {
    let get = |k: &str| stored.and_then(|s| s.get(k)).and_then(Value::as_u64);
    let top = |k: &str, now: u64| json!(get(k).map_or(now, |was| was.max(now)));
    json!({
        "max_bytes": top("max_bytes", l.max_bytes as u64),
        "max_side": top("max_side", u64::from(l.max_side)),
        "max_frames": top("max_frames", u64::from(l.max_frames)),
    })
}

/// The sizes a kind of picture is made at (the worker's `cosmetics::profile`).
pub fn picture_profile(kind: CosmeticKind) -> &'static Profile {
    match kind {
        CosmeticKind::Badge => Profile::badge(),
        CosmeticKind::Paint => Profile::paint(),
    }
}

/// [`picture_profile`] by the name a picture check knows it by.
fn sizes_of(kind: CosmeticKind) -> Sizes {
    match kind {
        CosmeticKind::Badge => Sizes::Badge,
        CosmeticKind::Paint => Sizes::Paint,
    }
}

/// Whether a made picture lacks a size its kind is made at now (a badge from before 128, 256
/// and 512 px): making it again fills them in.
pub fn lacks_sizes(kind: CosmeticKind, files: &[EmoteFile]) -> bool {
    !files.is_empty() && !picture_profile(kind).is_complete(files.iter().map(|f| f.name.as_str()))
}

/// Checks a picture for its kind: badges square and at least 72×72, paints at least 64 tall
/// and at most 8:1 (wide).
pub fn check_dimensions(kind: CosmeticKind, width: u32, height: u32) -> ApiResult<()> {
    let (ok, message) = match kind {
        CosmeticKind::Badge => (
            width == height && width >= BADGE_MIN_SIDE,
            "Badge pictures must be square and at least 72×72 px.",
        ),
        CosmeticKind::Paint if height < PAINT_MIN_HEIGHT => {
            (false, "Paint pictures must be at least 64 px tall.")
        }
        CosmeticKind::Paint => (
            u64::from(width) <= u64::from(height) * u64::from(PAINT_MAX_ASPECT),
            "Paint pictures can be at most 8 times as wide as they are tall (8:1).",
        ),
    };
    if ok {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "bad_dimensions",
        message,
    ))
}

/// Platform user IDs from a lookup: at most 100, digits only, each once.
pub fn user_ids(raw: &[String]) -> ApiResult<Vec<String>> {
    if raw.len() > LOOKUP_LIMIT {
        return Err(ApiError::limit(
            "too_many",
            "You can request up to 100 users at once.",
            LOOKUP_LIMIT as u64,
            cyex_tv_shared::limit_errors::n(raw.len()),
        ));
    }
    let mut seen = HashSet::new();
    Ok(raw
        .iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()))
        .filter(|id| seen.insert(id.clone()))
        .collect())
}

// Views

fn files_of(variants: &Value) -> Vec<EmoteFile> {
    match variants {
        Value::Array(items) => items
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect(),
        _ => Vec::new(),
    }
}

fn kind_of(image: &Image) -> CosmeticKind {
    CosmeticKind::parse(&image.kind).unwrap_or(CosmeticKind::Badge)
}

pub fn image_view(image: &Image, cdn_url: &str) -> CosmeticImage {
    let files = files_of(&image.variants);
    let kind = kind_of(image);
    let ready = files.iter().any(|f| f.format == ImageFormat::Webp);
    let host = format!(
        "{cdn_url}/{}",
        cosmetic_prefix(kind.as_str(), &sigv4::hex(&image.sha256))
    );
    CosmeticImage {
        id: ids::to_text(image.id),
        kind,
        files: EmoteFile::with_urls(files, &host),
        host,
        animated: image.animated,
        width: u32::try_from(image.width).unwrap_or(0),
        height: u32::try_from(image.height).unwrap_or(0),
        ready,
        created_at: time(image.created_at),
    }
}

fn badge_view(row: &db::Badge, images: &HashMap<Uuid, Image>, cdn: &str) -> Option<Badge> {
    Some(Badge {
        id: ids::to_text(row.id),
        name: row.name.clone(),
        tooltip: row.tooltip.clone(),
        image: image_view(images.get(&row.image_id)?, cdn),
        created_at: time(row.created_at),
        updated_at: time(row.updated_at),
        requires_subscription: row.requires_subscription,
    })
}

fn paint_view(row: &db::Paint, images: &HashMap<Uuid, Image>, cdn: &str) -> Paint {
    Paint {
        id: ids::to_text(row.id),
        name: row.name.clone(),
        kind: PaintKind::parse(&row.kind).unwrap_or(PaintKind::LinearGradient),
        angle: u16::try_from(row.angle).unwrap_or(90),
        repeat: row.repeat,
        shape: PaintShape::parse(&row.shape).unwrap_or_default(),
        color: row.color.clone(),
        stops: serde_json::from_value(row.stops.clone()).unwrap_or_default(),
        shadows: serde_json::from_value(row.shadows.clone()).unwrap_or_default(),
        image: row
            .image_id
            .and_then(|id| images.get(&id))
            .map(|i| image_view(i, cdn)),
        created_at: time(row.created_at),
        updated_at: time(row.updated_at),
        requires_subscription: row.requires_subscription,
    }
}

async fn images_for(conn: &mut PgConnection, ids: Vec<Uuid>) -> ApiResult<HashMap<Uuid, Image>> {
    Ok(db::images(conn, &ids)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| (i.id, i))
        .collect())
}

/// Badges and paints (all, or only the given IDs), as the API shows them.
pub(crate) async fn build(
    conn: &mut PgConnection,
    cdn: &str,
    badge_ids: Option<&[Uuid]>,
    paint_ids: Option<&[Uuid]>,
) -> ApiResult<(Vec<Badge>, Vec<Paint>)> {
    let badges = db::badges(conn, badge_ids).await.map_err(db_error)?;
    let paints = db::paints(conn, paint_ids).await.map_err(db_error)?;
    let image_ids: Vec<Uuid> = badges
        .iter()
        .map(|b| b.image_id)
        .chain(paints.iter().filter_map(|p| p.image_id))
        .collect();
    let images = images_for(conn, image_ids).await?;
    Ok((
        badges
            .iter()
            .filter_map(|b| badge_view(b, &images, cdn))
            .collect(),
        paints.iter().map(|p| paint_view(p, &images, cdn)).collect(),
    ))
}

async fn one_badge(conn: &mut PgConnection, cdn: &str, id: Uuid) -> ApiResult<Badge> {
    build(conn, cdn, Some(&[id]), Some(&[]))
        .await?
        .0
        .pop()
        .ok_or_else(not_found)
}

async fn one_paint(conn: &mut PgConnection, cdn: &str, id: Uuid) -> ApiResult<Paint> {
    build(conn, cdn, Some(&[]), Some(&[id]))
        .await?
        .1
        .pop()
        .ok_or_else(not_found)
}

pub(crate) fn summary(map: &HashMap<Uuid, reads::Summary>, id: Uuid) -> AccountSummary {
    match map.get(&id) {
        Some(s) => AccountSummary::from(s),
        None => AccountSummary {
            id: ids::to_text(id),
            display_name: String::new(),
            avatar: None,
            avatar_custom: None,
            avatar_platform: None,
        },
    }
}

// Events and audit

/// Publishes the event on the public topic: the catalog lists every cosmetic, so each change is
/// told, from creation on (ADR 0089).
async fn publish_cosmetic(
    conn: &mut PgConnection,
    event_type: EventType,
    kind: CosmeticKind,
    id: Uuid,
    cosmetic: Option<Value>,
) -> ApiResult<()> {
    let mut payload = json!({ "cosmetic_kind": kind.as_str(), "cosmetic_id": ids::to_text(id) });
    if let Some(c) = cosmetic {
        payload["cosmetic"] = c;
    }
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type,
            topics: vec![outbox::COSMETICS_TOPIC.to_owned()],
            set_id: None,
            payload,
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Tells the public topic about a cosmetic that has just been released: it is held by exactly one
/// account (the first grant) or in a shop item on sale. Chat clients add it to their catalog
/// (`cosmetic.updated`); the first time ever, `cosmetic.released` follows, for announcing it.
/// Others are left alone, so a popular item does not make an event per sale.
pub(crate) async fn announce_release(
    conn: &mut PgConnection,
    cdn: &str,
    kind: CosmeticKind,
    id: Uuid,
    only_first_holder: bool,
) -> ApiResult<()> {
    if only_first_holder && db::holders(conn, kind, id).await.map_err(db_error)? != 1 {
        return Ok(());
    }
    // Not released after all (a shop item saved hidden or for later): nothing to tell.
    if !db::is_released(conn, kind, id, chrono::Utc::now())
        .await
        .map_err(db_error)?
    {
        return Ok(());
    }
    let body = match kind {
        CosmeticKind::Badge => one_badge(conn, cdn, id)
            .await
            .map(|b| (b.name.clone(), to_json(&b))),
        CosmeticKind::Paint => one_paint(conn, cdn, id)
            .await
            .map(|p| (p.name.clone(), to_json(&p))),
    };
    let Ok((name, body)) = body else {
        return Ok(());
    };
    publish_cosmetic(
        conn,
        EventType::CosmeticUpdated,
        kind,
        id,
        Some(body.clone()),
    )
    .await?;
    // The first release ever is also announced, for sites and chat bots that post new cosmetics.
    db::announce_first(conn, kind, id, &name, Some(body))
        .await
        .map_err(db_error)?;
    Ok(())
}

/// `user.cosmetics_updated` on every identity of the account, with what it shows now: a locked
/// pick (ADR 0047, 0050) goes out as none, so a lapsed subscriber's reward never reaches chat.
/// A blocked or deleted account shows nothing.
pub(crate) async fn publish_selection(conn: &mut PgConnection, account: Uuid) -> ApiResult<()> {
    let live = accounts::get(&mut *conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| {
            a.deleted_at.is_none()
                && (a.blocked_at.is_none()
                    || a.blocked_until.is_some_and(|u| u <= chrono::Utc::now()))
        });
    let ((badge, paint), font) = if live {
        let shown = db::shown_selection(&mut *conn, account)
            .await
            .map_err(db_error)?;
        let (_, font) = db::font(&mut *conn, account).await.map_err(db_error)?;
        (shown, font)
    } else {
        ((None, None), None)
    };
    let topics: Vec<String> = accounts::identities(conn, account)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| outbox::user_topic(i.platform, &i.platform_user_id))
        .collect();
    if topics.is_empty() {
        return Ok(());
    }
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::UserCosmeticsUpdated,
            topics,
            set_id: None,
            payload: json!({
                "badge_id": badge.map(ids::to_text),
                "paint_id": paint.map(ids::to_text),
                "font_id": fonts::shown(font),
            }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// [`publish_selection`] for an account that picked anything: what it may show can have changed,
/// not what it picked (a subscription started, a block came or went).
pub(crate) async fn publish_picks(conn: &mut PgConnection, account: Uuid) -> ApiResult<()> {
    if has_picks(&mut *conn, account).await? {
        publish_selection(conn, account).await?;
    }
    Ok(())
}

async fn has_picks(conn: &mut PgConnection, account: Uuid) -> ApiResult<bool> {
    let (badge, paint) = db::selection(&mut *conn, account).await.map_err(db_error)?;
    let (font, _) = db::font(conn, account).await.map_err(db_error)?;
    Ok(badge.is_some() || paint.is_some() || font.is_some())
}

/// Tells chat that a login which has just left `account` shows nothing any more.
pub(crate) async fn publish_unlinked(
    conn: &mut PgConnection,
    account: Uuid,
    platform: Platform,
    platform_user_id: &str,
) -> ApiResult<()> {
    if !has_picks(&mut *conn, account).await? {
        return Ok(());
    }
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::UserCosmeticsUpdated,
            topics: vec![outbox::user_topic(platform, platform_user_id)],
            set_id: None,
            payload: json!({ "badge_id": null, "paint_id": null, "font_id": null }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

// Public reads

/// The catalog: every badge and paint, the same for everyone (ADR 0089).
pub async fn catalog(state: &AppState) -> ApiResult<CosmeticCatalog> {
    let mut conn = errors::conn(state).await?;
    let (badges, paints) = build(&mut conn, &state.cdn_url, None, None).await?;
    Ok(CosmeticCatalog {
        badges,
        paints,
        fonts: fonts::list(&state.cdn_url),
    })
}

/// How many accounts own and show one badge or paint (`GET /v1/cosmetics/{id}/counts`); none for
/// an unknown ID.
pub async fn count(state: &AppState, id: &str) -> ApiResult<Option<CosmeticCount>> {
    let Ok(id) = parse_id(id) else {
        return Ok(None);
    };
    let mut conn = errors::conn(state).await?;
    for kind in [CosmeticKind::Badge, CosmeticKind::Paint] {
        if !db::exists(&mut conn, kind, id).await.map_err(db_error)? {
            continue;
        }
        let (owners, active) = db::counts(&mut conn, kind, &[id])
            .await
            .map_err(db_error)?
            .first()
            .map_or((0, 0), |(_, owners, active)| (*owners, *active));
        return Ok(Some(CosmeticCount {
            id: ids::to_text(id),
            owners: u64::try_from(owners).unwrap_or(0),
            active: u64::try_from(active).unwrap_or(0),
        }));
    }
    Ok(None)
}

/// How long the tally of [`counts`] is kept: it reads every entitlement and selection.
const COUNTS_TTL: std::time::Duration = std::time::Duration::from_secs(60);

/// How many accounts own and show each badge and paint (`GET /v1/cosmetics/counts`), zeros
/// included. Kept for a minute, by database, where the other hot answers are kept too (not in
/// tests).
pub async fn counts(state: &AppState) -> ApiResult<CosmeticCounts> {
    static KEPT: LazyLock<ShortCache<CosmeticCounts>> =
        LazyLock::new(|| ShortCache::new(COUNTS_TTL));
    /// One tally at a time; whoever waited finds it kept.
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    if !state.top_actors.is_on() {
        return tally(state).await;
    }
    let key = state
        .db
        .connect_options()
        .get_database()
        .unwrap_or_default()
        .to_owned();
    if let Some(kept) = KEPT.get(&key) {
        return Ok(kept);
    }
    let _turn = TURN.lock().await;
    if let Some(kept) = KEPT.get(&key) {
        return Ok(kept);
    }
    let counts = tally(state).await?;
    KEPT.put(key, counts.clone());
    Ok(counts)
}

async fn tally(state: &AppState) -> ApiResult<CosmeticCounts> {
    let mut conn = errors::conn(state).await?;
    let mut lists = Vec::with_capacity(2);
    for kind in [CosmeticKind::Badge, CosmeticKind::Paint] {
        let every = db::all_ids(&mut conn, kind).await.map_err(db_error)?;
        let found: HashMap<Uuid, (i64, i64)> = db::counts(&mut conn, kind, &every)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|(id, owners, active)| (id, (owners, active)))
            .collect();
        lists.push(
            every
                .into_iter()
                .map(|id| {
                    let (owners, active) = found.get(&id).copied().unwrap_or_default();
                    CosmeticCount {
                        id: ids::to_text(id),
                        owners: u64::try_from(owners).unwrap_or(0),
                        active: u64::try_from(active).unwrap_or(0),
                    }
                })
                .collect::<Vec<_>>(),
        );
    }
    let paints = lists.pop().unwrap_or_default();
    let badges = lists.pop().unwrap_or_default();
    Ok(CosmeticCounts { badges, paints })
}

/// What up to 100 accounts show, with the badges and paints themselves and the name colour of
/// their roles. Only live accounts showing a badge or paint are listed, and with
/// `with_name_color` also those with only a name colour; unknown IDs are skipped.
pub async fn account_cosmetics(
    state: &AppState,
    raw_ids: &[String],
    with_name_color: bool,
) -> ApiResult<Vec<cyex_tv_shared::model::AccountCosmetics>> {
    if raw_ids.len() > 100 {
        return Err(ApiError::limit(
            "too_many",
            "You can request up to 100 accounts at once.",
            100u32,
            cyex_tv_shared::limit_errors::n(raw_ids.len()),
        ));
    }
    let mut wanted: Vec<Uuid> = raw_ids
        .iter()
        .filter_map(|r| ids::from_text(r.trim()))
        .collect();
    wanted.sort();
    wanted.dedup();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = errors::conn(state).await?;
    let mut picks = db::selections_for_accounts(&mut conn, &wanted)
        .await
        .map_err(db_error)?;
    let colors = cyex_tv_db::roles::name_colors(&mut conn, &wanted)
        .await
        .map_err(db_error)?;
    if with_name_color {
        for account in colors.keys() {
            if !picks.iter().any(|p| p.0 == *account) {
                picks.push((*account, None, None, None));
            }
        }
        picks.sort_by_key(|p| p.0);
    }
    let badge_ids: Vec<Uuid> = picks.iter().filter_map(|p| p.1).collect();
    let paint_ids: Vec<Uuid> = picks.iter().filter_map(|p| p.2).collect();
    let (badges, paints) = build(
        &mut conn,
        &state.cdn_url,
        Some(&badge_ids),
        Some(&paint_ids),
    )
    .await?;
    Ok(picks
        .into_iter()
        .map(|(account, badge, paint, font)| {
            let badge = badge.and_then(|b| {
                let id = ids::to_text(b);
                badges.iter().find(|x| x.id == id).cloned()
            });
            let paint = paint.and_then(|p| {
                let id = ids::to_text(p);
                paints.iter().find(|x| x.id == id).cloned()
            });
            cyex_tv_shared::model::AccountCosmetics {
                account_id: ids::to_text(account),
                badge,
                paint,
                font_id: fonts::shown(font),
                name_color: colors.get(&account).cloned(),
            }
        })
        .filter(|c| {
            c.badge.is_some()
                || c.paint.is_some()
                || c.font_id.is_some()
                || (with_name_color && c.name_color.is_some())
        })
        .collect())
}

/// What up to 100 chatters show. Only those showing something are listed.
pub async fn user_cosmetics(
    state: &AppState,
    platform: Platform,
    raw_ids: &[String],
) -> ApiResult<Vec<UserCosmetics>> {
    let wanted = user_ids(raw_ids)?;
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let read = |users: Vec<String>| async move {
        let mut conn = errors::conn(state).await?;
        Ok(db::selections_for_users(&mut conn, platform, &users)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|s| UserCosmetics {
                platform_user_id: s.platform_user_id,
                badge_id: s.badge_id.map(ids::to_text),
                paint_id: s.paint_id.map(ids::to_text),
                font_id: fonts::shown(s.font_id),
            })
            .filter(|c| c.badge_id.is_some() || c.paint_id.is_some() || c.font_id.is_some())
            .collect())
    };
    state.looks.find(platform, &wanted, read).await
}

// The account's own

/// Whose cosmetics the caller acts on: their own, or an account they edit with `profile`. Staff
/// who grant cosmetics may also act on any account (from its profile): true for those.
async fn subject(
    conn: &mut PgConnection,
    caller: &Caller,
    raw: Option<&str>,
) -> ApiResult<(Uuid, bool)> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((caller.account_id, false));
    };
    let owner = parse_id(raw)?;
    if owner == caller.account_id
        || has_flag(
            conn,
            owner,
            caller.account_id,
            cyex_tv_shared::model::EditorPermission::Profile,
        )
        .await?
    {
        return Ok((owner, false));
    }
    if crate::catalog::holds_any(conn, caller, &[permissions::COSMETICS_GRANT]).await? {
        return Ok((owner, true));
    }
    Err(forbidden(
        "Only the account owner, editors with the profile permission and staff with cosmetics.grant can do this.",
    ))
}

/// Staff change what another account has or shows only within their reach
/// ([`crate::editors::staff_target`]): never an owner's, and only below their highest role.
/// Their own is theirs to change.
pub(crate) async fn staff_reach(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
) -> ApiResult<()> {
    if account == caller.account_id {
        return Ok(());
    }
    crate::editors::staff_target(
        state,
        conn,
        caller,
        account,
        "Only the owner can change their own cosmetics and event sets.",
    )
    .await
}

/// Nobody but the owner gives something to themselves, as with roles.
pub(crate) fn not_to_oneself(caller: &Caller, account: Uuid) -> ApiResult<()> {
    if account == caller.account_id && !caller.owner {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't give this to yourself. Someone else has to do it.",
        ));
    }
    Ok(())
}

/// What an account shows, as the audit log and the notice about a change have it.
fn shown_json((badge, paint): (Option<Uuid>, Option<Uuid>), font: Option<String>) -> Value {
    json!({
        "badge_id": badge.map(ids::to_text),
        "paint_id": paint.map(ids::to_text),
        "font_id": fonts::shown(font),
    })
}

async fn owned_of(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<OwnedCosmetics> {
    let badge_ids = db::owned(conn, CosmeticKind::Badge, account)
        .await
        .map_err(db_error)?;
    let paint_ids = db::owned(conn, CosmeticKind::Paint, account)
        .await
        .map_err(db_error)?;
    let (badges, paints) = build(conn, &state.cdn_url, Some(&badge_ids), Some(&paint_ids)).await?;
    // What shows: a subscriber-only pick without a subscription shows as none (ADR 0047).
    let (badge, paint) = db::shown_selection(conn, account).await.map_err(db_error)?;
    let (_, font) = db::font(conn, account).await.map_err(db_error)?;
    let can_use_fonts = db::can_use_fonts(conn, account).await.map_err(db_error)?;
    let subscribed = subscriptions::is_subscriber(conn, account)
        .await
        .map_err(db_error)?;
    let ends = subscriptions::ends_at(conn, account)
        .await
        .map_err(db_error)?;
    let summaries = reads::summaries(conn, &[account]).await.map_err(db_error)?;
    // Locked ones (ADR 0047, 0050): listed greyed out, not pickable.
    let texts = |v: Vec<Uuid>| v.into_iter().map(ids::to_text).collect::<Vec<_>>();
    let locked_badges = db::locked_ids(conn, CosmeticKind::Badge, account)
        .await
        .map_err(db_error)?;
    let locked_paints = db::locked_ids(conn, CosmeticKind::Paint, account)
        .await
        .map_err(db_error)?;
    let reward_badges = db::reward_ids(conn, CosmeticKind::Badge, account)
        .await
        .map_err(db_error)?;
    let reward_paints = db::reward_ids(conn, CosmeticKind::Paint, account)
        .await
        .map_err(db_error)?;
    Ok(OwnedCosmetics {
        account: summary(&summaries, account),
        badges,
        paints,
        badge_id: badge.map(ids::to_text),
        paint_id: paint.map(ids::to_text),
        font_id: fonts::shown(font),
        can_use_fonts,
        subscribed,
        subscription_ends_at: ends.map(time),
        locked_badge_ids: texts(locked_badges),
        locked_paint_ids: texts(locked_paints),
        reward_badge_ids: texts(reward_badges),
        reward_paint_ids: texts(reward_paints),
    })
}

/// The caller's cosmetics, or those of an account they edit with `profile`.
pub async fn my_cosmetics(
    state: &AppState,
    caller: &Caller,
    account_id: Option<&str>,
) -> ApiResult<OwnedCosmetics> {
    let mut conn = errors::conn(state).await?;
    let (account, _) = subject(&mut conn, caller, account_id).await?;
    // People allow a registered app to see *their* cosmetics, not those of accounts they edit.
    if account != caller.account_id
        && caller
            .app_client
            .as_deref()
            .is_some_and(|id| id != cyex_tv_auth::app::DECK.id)
    {
        return Err(forbidden("Apps can only read your own cosmetics."));
    }
    owned_of(state, &mut conn, account).await
}

/// Every badge and paint `account_id` owns (public). An unknown, deleted or blocked account owns
/// none.
pub async fn collection(state: &AppState, account_id: &str) -> ApiResult<CosmeticCollection> {
    let account = parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    let live = accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    let (badge_ids, paint_ids) = if live {
        (
            db::owned(&mut conn, CosmeticKind::Badge, account)
                .await
                .map_err(db_error)?,
            db::owned(&mut conn, CosmeticKind::Paint, account)
                .await
                .map_err(db_error)?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let (badges, paints) = build(
        &mut conn,
        &state.cdn_url,
        Some(&badge_ids),
        Some(&paint_ids),
    )
    .await?;
    Ok(CosmeticCollection {
        account_id: ids::to_text(account),
        badges,
        paints,
    })
}

/// What a selection field does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Keep,
    Clear,
    Set(String),
}

fn picked(current: Option<Uuid>, pick: &Pick) -> ApiResult<Option<Uuid>> {
    match pick {
        Pick::Keep => Ok(current),
        Pick::Clear => Ok(None),
        Pick::Set(raw) if raw.trim().is_empty() => Ok(None),
        Pick::Set(raw) => parse_id(raw).map(Some),
    }
}

/// Picks the badge and paint an account shows, from what it owns, and the font of its name. A
/// pick by staff (`cosmetics.grant`) is audited as theirs, and the account is told.
pub async fn select(
    state: &AppState,
    caller: &Caller,
    owner_id: Option<&str>,
    badge: &Pick,
    paint: &Pick,
    font: &Pick,
) -> ApiResult<OwnedCosmetics> {
    choice_limited(state, caller)?;
    let mut conn = errors::conn(state).await?;
    let (account, by_staff) = subject(&mut conn, caller, owner_id).await?;
    if by_staff {
        staff_reach(state, &mut conn, caller, account).await?;
    }
    // People allow a registered app to choose *their* cosmetics, not those of accounts they edit.
    if account != caller.account_id
        && caller
            .app_client
            .as_deref()
            .is_some_and(|id| id != cyex_tv_auth::app::DECK.id)
    {
        return Err(forbidden("Apps can only choose your own cosmetics."));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::selection(&mut tx, account).await.map_err(db_error)?;
    let shown_before = db::shown_selection(&mut tx, account)
        .await
        .map_err(db_error)?;
    let after = (picked(before.0, badge)?, picked(before.1, paint)?);
    let (font_before, font_shown) = db::font(&mut tx, account).await.map_err(db_error)?;
    let font_after = match font {
        Pick::Keep => font_before.clone(),
        Pick::Set(id) if !id.trim().is_empty() => {
            let Some(known) = fonts::known(id.trim()) else {
                return Err(not_found());
            };
            if !db::can_use_fonts(&mut tx, account)
                .await
                .map_err(db_error)?
            {
                return Err(subscription_required());
            }
            Some(known.to_owned())
        }
        _ => None,
    };
    for (kind, id) in [
        (CosmeticKind::Badge, after.0),
        (CosmeticKind::Paint, after.1),
    ] {
        if let Some(id) = id
            && !db::owns(&mut tx, kind, account, id)
                .await
                .map_err(db_error)?
        {
            return Err(conflict(
                "not_owned",
                "You can only use cosmetics the account owns.",
            ));
        }
    }
    // Picking a locked cosmetic needs a subscription: a subscriber-only one (ADR 0047), or one
    // held through a subscriber reward (ADR 0050), even when it is the stored pick already (it
    // shows as none while locked). A field left out keeps its pick: that is never refused.
    let set = |pick: &Pick, id: Option<Uuid>| matches!(pick, Pick::Set(_)).then_some(id).flatten();
    let newly = [
        (CosmeticKind::Badge, set(badge, after.0)),
        (CosmeticKind::Paint, set(paint, after.1)),
    ];
    for (kind, id) in newly {
        let Some(id) = id else { continue };
        if db::locked(&mut tx, kind, account, id)
            .await
            .map_err(db_error)?
        {
            return Err(subscription_required());
        }
    }
    if after != before || font_after != font_before {
        // Everyone in the account's chats hears of each change, so they come only so fast.
        state.looks.change(account).map_err(|wait| {
            errors::rate_limited_in("Too many changes at once. Try again in a moment.", wait)
        })?;
        // A pick can release a cosmetic nobody holds (one worn through All cosmetics): chat
        // clients hear about it before the pick that shows it, so they can draw it.
        let now = chrono::Utc::now();
        let mut unreleased = Vec::new();
        for (kind, id) in newly {
            let Some(id) = id else { continue };
            if !db::is_released(&mut tx, kind, id, now)
                .await
                .map_err(db_error)?
            {
                unreleased.push((kind, id));
            }
        }
        db::select(&mut tx, account, after.0, after.1)
            .await
            .map_err(db_error)?;
        if font_after != font_before {
            db::set_font(&mut tx, account, font_after.as_deref())
                .await
                .map_err(db_error)?;
        }
        for (kind, id) in unreleased {
            announce_release(&mut tx, &state.cdn_url, kind, id, false).await?;
        }
        publish_selection(&mut tx, account).await?;
        // The owner's own picks are audited too: they are on their public activity feed, so it
        // records what shows (a locked pick as none), like the event.
        let shown_after = db::shown_selection(&mut tx, account)
            .await
            .map_err(db_error)?;
        let (_, font_now) = db::font(&mut tx, account).await.map_err(db_error)?;
        let mut after_json = shown_json(shown_after, font_now);
        if by_staff {
            crate::account::notify(&mut tx, account, "account.cosmetics_changed", &after_json)
                .await?;
            after_json["via"] = json!(permissions::COSMETICS_GRANT);
        } else if account != caller.account_id {
            after_json["via"] = json!("account_editor");
        }
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("cosmetics.selected", "account", &ids::to_text(account))
                .change(Some(shown_json(shown_before, font_shown)), Some(after_json))
                .subject(Some(account)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    owned_of(state, &mut conn, account).await
}

/// `403 subscription_required`: a subscriber-only cosmetic picked without a subscription.
pub fn subscription_required() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "subscription_required",
        "Only subscribers can show that. You keep it, and can show it once you subscribe.",
    )
}

/// Makes a badge or paint subscriber-only, or not (ADR 0047). Owners keep it either way; who
/// isn't a subscriber shows none instead. False when it already was so. Needs
/// `cosmetics.manage`. Audited; publishes `cosmetic.updated`.
pub async fn set_requires_subscription(
    state: &AppState,
    caller: &Caller,
    kind: CosmeticKind,
    id: &str,
    required: bool,
) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, managers(kind)).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let changed =
        apply_requires_subscription(state, &mut tx, caller, kind, id, Some(required)).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(changed)
}

/// Sets the flag inside a write, audits and announces a change. `NotFound` when it isn't there.
async fn apply_requires_subscription(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    kind: CosmeticKind,
    id: Uuid,
    required: Option<bool>,
) -> ApiResult<bool> {
    let Some(required) = required else {
        return Ok(false);
    };
    let changed = db::set_requires_subscription(tx, kind, id, required)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if !changed {
        return Ok(false);
    }
    let (action, target, body) = match kind {
        CosmeticKind::Badge => (
            "badge.updated",
            "badge",
            to_json(&one_badge(tx, &state.cdn_url, id).await?),
        ),
        CosmeticKind::Paint => (
            "paint.updated",
            "paint",
            to_json(&one_paint(tx, &state.cdn_url, id).await?),
        ),
    };
    record_audit(
        tx,
        caller.account_id,
        Audit::new(action, target, &ids::to_text(id)).change(
            Some(json!({ "requires_subscription": !required })),
            Some(json!({ "requires_subscription": required })),
        ),
    )
    .await?;
    publish_cosmetic(tx, EventType::CosmeticUpdated, kind, id, Some(body)).await?;
    Ok(true)
}

// Staff: pictures

/// Stores a staff-uploaded picture and queues its files. Needs `cosmetics.manage`.
pub async fn upload_image(
    state: &AppState,
    caller: &Caller,
    kind: CosmeticKind,
    file: Bytes,
) -> ApiResult<CosmeticImage> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, managers(kind)).await?;
    drop(conn);
    rate_limited(state, caller)?;
    image_from_bytes(state, caller, kind, file).await
}

/// The cosmetics rate limit, for a direct upload (counted once, when its URL is asked for).
pub(crate) fn upload_rate_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    rate_limited(state, caller)
}

/// [`upload_image`] after its permission and rate checks: the bytes are checked (format, decode,
/// limits, shape, animated sizes) and stored, and the picture made. A direct upload's finalize
/// runs this on the stored object (ADR 0036).
pub(crate) async fn image_from_bytes(
    state: &AppState,
    caller: &Caller,
    kind: CosmeticKind,
    file: Bytes,
) -> ApiResult<CosmeticImage> {
    let Some(store) = state.store.clone() else {
        return Err(ApiError::unavailable("Uploads aren't available right now."));
    };
    let own = state.limits.load(&state.db, caller.account_id).await;
    let limits = picture_limits_for(kind, &own);
    let gate = crate::check_gate::gate();
    let probe = gate
        .probe(file.clone(), limits)
        .await?
        .map_err(|err| crate::upload::media_error_sized(err, &limits, file.len()))?;
    check_dimensions(kind, probe.width, probe.height)?;
    if probe.animated && picture_profile(kind).max_animated_scale_bytes.is_some() {
        // An animated badge must animate in chat: its 72 px file at most 512 KB. Said now, not
        // after the worker tried.
        gate.animated_sizes(file.clone(), limits, sizes_of(kind))
            .await?
            .map_err(media_error)?;
    }
    let sha256: [u8; 32] = Sha256::digest(&file).into();
    let sha_hex = sigv4::hex(&sha256);
    let key = cosmetic_original_key(&sha_hex);
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);

    // The original is stored first, with no connection held while storage answers. Its key is
    // the hash of its bytes, so one that is there already is the same file.
    let had_original = store.exists(&key).await.map_err(|err| {
        tracing::error!(error = %err, "checking a cosmetic picture in storage failed");
        ApiError::unavailable("Uploads aren't available right now.")
    })?;
    if !had_original {
        store
            .put(
                &key,
                file,
                Put {
                    content_type: probe.format.mime(),
                    cache_control: None,
                },
            )
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "storing a cosmetic original failed");
                ApiError::unavailable("Uploads aren't available right now.")
            })?;
    }

    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (image, created) = db::insert_image(
        &mut tx,
        &NewImage {
            kind,
            sha256: &sha256,
            mime: probe.format.mime(),
            width: side(probe.width),
            height: side(probe.height),
            frame_count: side(probe.frames),
            animated: probe.animated,
            storage_key: &key,
            created_by: Some(caller.account_id),
        },
    )
    .await
    .map_err(db_error)?;
    let mut view = image_view(&image, &state.cdn_url);
    // Bytes we know whose original was gone from storage (it moved, or lost it): the record still
    // says made, so nothing would happen. Forget the files and make them again.
    if !created && !had_original {
        db::set_image_variants(&mut tx, image.id, &json!([]))
            .await
            .map_err(db_error)?;
        view.files.clear();
        view.ready = false;
    }
    if created {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "cosmetic_image.uploaded",
                "cosmetic_image",
                &ids::to_text(image.id),
            )
            .change(
                None,
                Some(json!({ "kind": kind.as_str(), "sha256": sha_hex })),
            ),
        )
        .await?;
    }
    // What the picture is made under: the uploader's limits, widened when the same picture was
    // uploaded under bigger ones before. The worker and a later remake use these.
    let stored = db::image_limits(&mut tx, image.id)
        .await
        .map_err(db_error)?;
    let made_under = widen(stored.as_ref(), &limits);
    if stored.as_ref() != Some(&made_under) {
        db::set_image_limits(&mut tx, image.id, &made_under)
            .await
            .map_err(db_error)?;
    }
    if created || !view.ready || lacks_sizes(kind, &view.files) {
        // Again for a picture whose files never got made, or were made before a size existed:
        // the job is safe to repeat.
        jobs::enqueue(
            &mut tx,
            TRANSCODE_JOB,
            &json!({ "image_id": ids::to_text(image.id), "limits": made_under }),
            5,
        )
        .await
        .map_err(db_error)?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// A picture, to see whether its files are made. Needs `cosmetics.manage`.
pub async fn image(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Option<CosmeticImage>> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, ANY_KIND).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    Ok(db::get_image(&mut conn, id)
        .await
        .map_err(db_error)?
        .map(|i| image_view(&i, &state.cdn_url)))
}

/// Makes a picture's files again from its stored original (a badge made before 128, 256 and 512
/// px gets them). The files it has stay in use until the new set is recorded. Needs
/// `cosmetics.manage`. Audited as `cosmetic_image.remade`.
pub async fn remake_image(state: &AppState, caller: &Caller, id: &str) -> ApiResult<CosmeticImage> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, ANY_KIND).await?;
    rate_limited(state, caller)?;
    let Some(store) = state.store.clone() else {
        return Err(ApiError::unavailable(
            "Pictures can't be processed right now.",
        ));
    };
    let image = match ids::from_text(id.trim()) {
        Some(id) => db::get_image(&mut conn, id).await.map_err(db_error)?,
        None => None,
    }
    .ok_or_else(not_found)?;
    require_any(&mut conn, caller, managers(kind_of(&image))).await?;
    // No connection is held while storage answers.
    drop(conn);
    let original = store.exists(&image.storage_key).await.map_err(|err| {
        tracing::error!(error = %err, "checking a cosmetic original in storage failed");
        ApiError::unavailable("Pictures can't be processed right now.")
    })?;
    if !original {
        return Err(conflict(
            "original_missing",
            "The original file for this picture is missing from storage. Upload it again to reprocess it.",
        ));
    }
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // Made again under the limits it was uploaded under, not the remaker's.
    let mut payload = json!({ "image_id": ids::to_text(image.id) });
    if let Some(limits) = db::image_limits(&mut tx, image.id)
        .await
        .map_err(db_error)?
    {
        payload["limits"] = limits;
    }
    jobs::enqueue(&mut tx, TRANSCODE_JOB, &payload, 5)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "cosmetic_image.remade",
            "cosmetic_image",
            &ids::to_text(image.id),
        )
        .change(
            None,
            Some(json!({ "kind": image.kind, "sha256": sigv4::hex(&image.sha256) })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(image_view(&image, &state.cdn_url))
}

/// A picture of `kind` whose files are made.
async fn ready_image(conn: &mut PgConnection, kind: CosmeticKind, id: Uuid) -> ApiResult<()> {
    let image = db::get_image(conn, id)
        .await
        .map_err(db_error)?
        .filter(|i| kind_of(i) == kind)
        .ok_or_else(|| {
            bad(
                "bad_image",
                format!("No {} picture found with that ID.", kind.as_str()),
            )
        })?;
    if !files_of(&image.variants)
        .iter()
        .any(|f| f.format == ImageFormat::Webp)
    {
        return Err(conflict(
            "image_not_ready",
            "This picture is still processing. Try again in a moment.",
        ));
    }
    Ok(())
}

// Staff: badges

pub async fn create_badge(
    state: &AppState,
    caller: &Caller,
    input: &CreateBadge,
) -> ApiResult<Badge> {
    let name = clean_cosmetic_name(&input.name)?;
    let tip = tooltip_or(input.tooltip.as_deref(), &name)?;
    let image_id = parse_id(&input.image_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, BADGES).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    ready_image(&mut tx, CosmeticKind::Badge, image_id).await?;
    let row = db::create_badge(&mut tx, &name, &tip, image_id, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    if input.requires_subscription == Some(true) {
        db::set_requires_subscription(&mut tx, CosmeticKind::Badge, row.id, true)
            .await
            .map_err(db_error)?;
    }
    let badge = one_badge(&mut tx, &state.cdn_url, row.id).await?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("badge.created", "badge", &ids::to_text(row.id))
            .change(None, Some(to_json(&badge))),
    )
    .await?;
    publish_cosmetic(
        &mut tx,
        EventType::CosmeticCreated,
        CosmeticKind::Badge,
        row.id,
        Some(to_json(&badge)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(badge)
}

pub async fn update_badge(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &UpdateBadge,
) -> ApiResult<Badge> {
    let id = parse_id(id)?;
    let name = input.name.as_deref().map(clean_cosmetic_name).transpose()?;
    let image_id = input.image_id.as_deref().map(parse_id).transpose()?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, BADGES).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = one_badge(&mut tx, &state.cdn_url, id).await?;
    // An emptied tooltip becomes the badge's name (the new one when it is renamed too).
    let tip = match input.tooltip.as_deref() {
        Some(raw) => Some(tooltip_or(
            Some(raw),
            name.as_deref().unwrap_or(&before.name),
        )?),
        None => None,
    };
    if let Some(image_id) = image_id {
        ready_image(&mut tx, CosmeticKind::Badge, image_id).await?;
    }
    db::update_badge(&mut tx, id, name.as_deref(), tip.as_deref(), image_id)
        .await
        .map_err(db_error)?;
    if let Some(required) = input.requires_subscription {
        db::set_requires_subscription(&mut tx, CosmeticKind::Badge, id, required)
            .await
            .map_err(db_error)?;
    }
    let badge = one_badge(&mut tx, &state.cdn_url, id).await?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("badge.updated", "badge", &ids::to_text(id))
            .change(Some(to_json(&before)), Some(to_json(&badge))),
    )
    .await?;
    publish_cosmetic(
        &mut tx,
        EventType::CosmeticUpdated,
        CosmeticKind::Badge,
        id,
        Some(to_json(&badge)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(badge)
}

/// What the website calls badges on its own pages (ADR 0109), only those staff gave such a name.
pub async fn badge_site_names(state: &AppState) -> ApiResult<Vec<BadgeSiteName>> {
    let mut conn = errors::conn(state).await?;
    let names = db::badge_site_names(&mut conn).await.map_err(db_error)?;
    Ok(names
        .into_iter()
        .map(|(id, site_name)| BadgeSiteName {
            badge_id: ids::to_text(id),
            site_name,
        })
        .collect())
}

/// Sets what the website calls a badge; `None` or empty: its own name again. The badge itself stays
/// as it is, so no client is told.
pub async fn set_badge_site_name(
    state: &AppState,
    caller: &Caller,
    id: &str,
    site_name: Option<&str>,
) -> ApiResult<Option<BadgeSiteName>> {
    let id = parse_id(id)?;
    let name = site_name
        .filter(|n| !n.trim().is_empty())
        .map(clean_cosmetic_name)
        .transpose()?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, BADGES).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    one_badge(&mut tx, &state.cdn_url, id).await?;
    let before = db::set_badge_site_name(&mut tx, id, name.as_deref())
        .await
        .map_err(db_error)?;
    if before != name {
        let shown = |name: &Option<String>| name.as_ref().map(|n| json!({ "site_name": n }));
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("badge.updated", "badge", &ids::to_text(id))
                .change(shown(&before), shown(&name)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(name.map(|site_name| BadgeSiteName {
        badge_id: ids::to_text(id),
        site_name,
    }))
}

/// Deletes a badge: every account loses it and stops showing it.
pub async fn delete_badge(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_MANAGE, permissions::COSMETICS_DELETE],
    )
    .await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Ok(before) = one_badge(&mut tx, &state.cdn_url, id).await else {
        return Ok(false);
    };
    db::delete_badge(&mut tx, id).await.map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("badge.deleted", "badge", &ids::to_text(id))
            .change(Some(to_json(&before)), None),
    )
    .await?;
    publish_cosmetic(
        &mut tx,
        EventType::CosmeticDeleted,
        CosmeticKind::Badge,
        id,
        None,
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

// Staff: paints

async fn paint_write(
    state: &AppState,
    caller: &Caller,
    id: Option<Uuid>,
    input: &PaintInput,
) -> ApiResult<Paint> {
    let checked = paint_input(input)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, PAINTS).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = match id {
        Some(id) => Some(one_paint(&mut tx, &state.cdn_url, id).await?),
        None => None,
    };
    if let Some(image_id) = checked.image_id {
        ready_image(&mut tx, CosmeticKind::Paint, image_id).await?;
    }
    let stops = to_json(&checked.stops);
    let shadows = to_json(&checked.shadows);
    let fields = PaintFields {
        name: &checked.name,
        kind: checked.kind.as_str(),
        angle: i32::from(checked.angle),
        repeat: checked.repeat,
        shape: checked.shape.as_str(),
        color: checked.color.as_deref(),
        stops: &stops,
        shadows: &shadows,
        image_id: checked.image_id,
    };
    let row = match id {
        Some(id) => db::replace_paint(&mut tx, id, &fields).await,
        None => db::create_paint(&mut tx, &fields, Some(caller.account_id)).await,
    }
    .map_err(db_error)?;
    // Left out: unchanged on an update, false on a new paint (ADR 0047).
    if let Some(required) = input.requires_subscription {
        db::set_requires_subscription(&mut tx, CosmeticKind::Paint, row.id, required)
            .await
            .map_err(db_error)?;
    }
    let paint = one_paint(&mut tx, &state.cdn_url, row.id).await?;
    let (action, event) = match before {
        Some(_) => ("paint.updated", EventType::CosmeticUpdated),
        None => ("paint.created", EventType::CosmeticCreated),
    };
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(action, "paint", &ids::to_text(row.id))
            .change(before.as_ref().map(to_json), Some(to_json(&paint))),
    )
    .await?;
    publish_cosmetic(
        &mut tx,
        event,
        CosmeticKind::Paint,
        row.id,
        Some(to_json(&paint)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(paint)
}

pub async fn create_paint(
    state: &AppState,
    caller: &Caller,
    input: &PaintInput,
) -> ApiResult<Paint> {
    paint_write(state, caller, None, input).await
}

/// Replaces every field of a paint.
pub async fn update_paint(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &PaintInput,
) -> ApiResult<Paint> {
    let id = parse_id(id)?;
    paint_write(state, caller, Some(id), input).await
}

pub async fn delete_paint(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_MANAGE, permissions::COSMETICS_DELETE],
    )
    .await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Ok(before) = one_paint(&mut tx, &state.cdn_url, id).await else {
        return Ok(false);
    };
    db::delete_paint(&mut tx, id).await.map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("paint.deleted", "paint", &ids::to_text(id))
            .change(Some(to_json(&before)), None),
    )
    .await?;
    publish_cosmetic(
        &mut tx,
        EventType::CosmeticDeleted,
        CosmeticKind::Paint,
        id,
        None,
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

// Staff: entitlements

async fn exists(conn: &mut PgConnection, kind: CosmeticKind, id: Uuid) -> ApiResult<bool> {
    Ok(match kind {
        CosmeticKind::Badge => db::get_badge(conn, id).await.map_err(db_error)?.is_some(),
        CosmeticKind::Paint => db::get_paint(conn, id).await.map_err(db_error)?.is_some(),
    })
}

async fn entitlement_views(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    rows: Vec<db::EntitlementRow>,
) -> ApiResult<Vec<Entitlement>> {
    let people: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| std::iter::once(r.account_id).chain(r.granted_by))
        .collect();
    let summaries = reads::summaries(conn, &people).await.map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|r| Entitlement {
            account: summary(&summaries, r.account_id),
            kind,
            cosmetic_id: ids::to_text(r.cosmetic_id),
            source: EntitlementSource::parse(&r.source).unwrap_or(EntitlementSource::Grant),
            reason: r.reason,
            granted_by: r.granted_by.map(|g| summary(&summaries, g)),
            granted_at: time(r.granted_at),
        })
        .collect())
}

/// Gives an account a badge or paint, with an optional reason. Needs `cosmetics.grant`.
pub async fn grant(
    state: &AppState,
    caller: &Caller,
    input: &GrantCosmetic,
) -> ApiResult<Entitlement> {
    let why = optional_reason(input.reason.as_deref())?;
    let account = parse_id(&input.account_id)?;
    let cosmetic = parse_id(&input.cosmetic_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_GRANT]).await?;
    not_to_oneself(caller, account)?;
    rate_limited(state, caller)?;
    let live = accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live || !exists(&mut conn, input.kind, cosmetic).await? {
        return Err(not_found());
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let new = db::grant(
        &mut tx,
        input.kind,
        account,
        cosmetic,
        "grant",
        why.as_deref(),
        Some(caller.account_id),
    )
    .await
    .map_err(db_error)?;
    if !new {
        return Err(conflict(
            "already_owned",
            "That account already owns this cosmetic.",
        ));
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("cosmetic.granted", "account", &ids::to_text(account)).change(
            None,
            Some(match &why {
                Some(why) => json!({
                    "kind": input.kind.as_str(),
                    "cosmetic_id": ids::to_text(cosmetic),
                    "reason": why,
                }),
                None => json!({
                    "kind": input.kind.as_str(),
                    "cosmetic_id": ids::to_text(cosmetic),
                }),
            }),
        ),
    )
    .await?;
    let (rows, _) = db::entitlements(&mut tx, input.kind, Some(account), Some(cosmetic), 1, 0)
        .await
        .map_err(db_error)?;
    let out = entitlement_views(&mut tx, input.kind, rows)
        .await?
        .pop()
        .ok_or_else(ApiError::internal)?;
    announce_release(&mut tx, &state.cdn_url, input.kind, cosmetic, true).await?;
    let name = cosmetic_display_name(&mut tx, input.kind, cosmetic).await?;
    // No reason, no `reason` key: the notification then says nothing about one.
    let mut note = json!({
        "kind": input.kind.as_str(),
        "cosmetic_id": ids::to_text(cosmetic),
        "name": name,
    });
    if let Some(why) = &why {
        note["reason"] = json!(why);
    }
    crate::account::notify(&mut tx, account, "cosmetic.granted", &note).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Takes a badge or paint away; if the account showed it, it stops. What else gives it (a paid
/// order, a code, ...) takes over and can be revoked next. False when they didn't own it. Needs
/// `cosmetics.grant`.
pub async fn revoke(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    kind: CosmeticKind,
    cosmetic_id: &str,
    why: Option<&str>,
) -> ApiResult<bool> {
    let account = parse_id(account_id)?;
    let cosmetic = parse_id(cosmetic_id)?;
    let why = optional_reason(why)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_GRANT]).await?;
    staff_reach(state, &mut conn, caller, account).await?;
    rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let done = revoke_in(
        &mut tx,
        caller.account_id,
        account,
        kind,
        cosmetic,
        Losing::Staff,
        why.as_deref(),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(done.is_some())
}

/// Takes a badge or paint back in the caller's transaction ([`db::take_back`]): the entitlement,
/// a selection of it (published), the audit row and, when the account lost it, the notification.
/// `None` when the account held nothing of `losing`. The permission is the caller's check.
pub(crate) async fn revoke_in(
    tx: &mut PgConnection,
    actor: Uuid,
    account: Uuid,
    kind: CosmeticKind,
    cosmetic: Uuid,
    losing: Losing,
    why: Option<&str>,
) -> ApiResult<Option<TakenBack>> {
    let before = db::selection(&mut *tx, account).await.map_err(db_error)?;
    let Some(taken) = db::take_back(&mut *tx, kind, account, cosmetic, losing)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let after = db::selection(&mut *tx, account).await.map_err(db_error)?;
    if after != before {
        publish_selection(&mut *tx, account).await?;
    }
    record_audit(
        &mut *tx,
        actor,
        Audit::new("cosmetic.revoked", "account", &ids::to_text(account)).change(
            Some(json!({
                "kind": kind.as_str(),
                "cosmetic_id": ids::to_text(cosmetic),
                "source": taken.row.source,
                "reason": taken.row.reason,
            })),
            Some(json!({ "reason": why, "source": taken.now })),
        ),
    )
    .await?;
    if !taken.lost() {
        return Ok(Some(taken));
    }
    let name = cosmetic_display_name(&mut *tx, kind, cosmetic).await?;
    let mut note = json!({
        "kind": kind.as_str(),
        "cosmetic_id": ids::to_text(cosmetic),
        "name": name,
    });
    if let Some(why) = why {
        note["reason"] = json!(why);
    }
    crate::account::notify(&mut *tx, account, "cosmetic.revoked", &note).await?;
    Ok(Some(taken))
}

fn all_cosmetics_view(
    account: Uuid,
    flag: Option<(chrono::DateTime<chrono::Utc>, Option<Uuid>)>,
) -> AllCosmetics {
    AllCosmetics {
        account_id: ids::to_text(account),
        enabled: flag.is_some(),
        since: flag.map(|(at, _)| time(at)),
        by: flag.and_then(|(_, by)| by).map(ids::to_text),
    }
}

/// An account's "all cosmetics" flag. Needs `cosmetics.grant_all`, `cosmetics.grant` or
/// `entitlements.view`.
pub async fn all_cosmetics(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<AllCosmetics> {
    let account = parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::COSMETICS_GRANT_ALL,
            permissions::COSMETICS_GRANT,
            permissions::ENTITLEMENTS_VIEW,
        ],
    )
    .await?;
    let flag = db::all_cosmetics(&mut conn, account)
        .await
        .map_err(db_error)?;
    Ok(all_cosmetics_view(account, flag))
}

/// Turns an account's "all cosmetics" on or off. It makes the account entitled to every badge
/// and paint (a computed source: no rows are copied). Turning it off takes back only what it
/// gave: a badge or paint the account also holds through a grant, a purchase, a code or an event
/// stays, and what it showed but no longer owns is unequipped. The account is told when that
/// changed what it shows. Needs `cosmetics.grant_all` (its own permission: `cosmetics.grant` alone
/// grants single items). Audited.
pub async fn set_all_cosmetics(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    enabled: bool,
) -> ApiResult<AllCosmetics> {
    let account = parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_GRANT_ALL]).await?;
    if enabled {
        not_to_oneself(caller, account)?;
    }
    staff_reach(state, &mut conn, caller, account).await?;
    rate_limited(state, caller)?;
    let live = accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none());
    if !live {
        return Err(not_found());
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // What shows, not what is picked: a pick only this flag unlocked stays picked and shows as none.
    let before = db::shown_selection(&mut tx, account)
        .await
        .map_err(db_error)?;
    let (_, font_before) = db::font(&mut tx, account).await.map_err(db_error)?;
    let changed = db::set_all_cosmetics(&mut tx, account, enabled, caller.account_id)
        .await
        .map_err(db_error)?;
    if changed {
        let after = db::shown_selection(&mut tx, account)
            .await
            .map_err(db_error)?;
        let (_, font_after) = db::font(&mut tx, account).await.map_err(db_error)?;
        if after != before || font_after != font_before {
            publish_selection(&mut tx, account).await?;
            if !enabled && account != caller.account_id {
                let shown = shown_json(after, font_after);
                crate::account::notify(&mut tx, account, "account.cosmetics_changed", &shown)
                    .await?;
            }
        }
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                if enabled {
                    "cosmetics.all_enabled"
                } else {
                    "cosmetics.all_disabled"
                },
                "account",
                &ids::to_text(account),
            )
            .change(
                Some(json!({ "all_cosmetics": !enabled })),
                Some(json!({ "all_cosmetics": enabled })),
            ),
        )
        .await?;
    }
    let flag = db::all_cosmetics(&mut tx, account)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(all_cosmetics_view(account, flag))
}

/// A badge's or paint's name, for notifications. `None` when it is gone.
pub(crate) async fn cosmetic_display_name(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
) -> ApiResult<Option<String>> {
    Ok(match kind {
        CosmeticKind::Badge => db::get_badge(conn, id)
            .await
            .map_err(db_error)?
            .map(|b| b.name),
        CosmeticKind::Paint => db::get_paint(conn, id)
            .await
            .map_err(db_error)?
            .map(|p| p.name),
    })
}

/// Who owns what, newest first: for one account, one cosmetic, or both. Needs `cosmetics.grant`.
pub async fn entitlements(
    state: &AppState,
    caller: &Caller,
    kind: CosmeticKind,
    account_id: Option<&str>,
    cosmetic_id: Option<&str>,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<EntitlementPage> {
    let filter = |raw: Option<&str>| {
        raw.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(parse_id)
            .transpose()
    };
    let account = filter(account_id)?;
    let cosmetic = filter(cosmetic_id)?;
    let paged = Paged::CosmeticEntitlements.paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_GRANT]).await?;
    let (rows, total) = db::entitlements(
        &mut conn,
        kind,
        account,
        cosmetic,
        paged.limit,
        paged.offset,
    )
    .await
    .map_err(db_error)?;
    Ok(EntitlementPage {
        items: entitlement_views(&mut conn, kind, rows).await?,
        total: u64::try_from(total).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(at: f64, c: &str) -> PaintStop {
        PaintStop {
            at,
            color: c.to_owned(),
        }
    }

    fn shadow(x: f64, y: f64, radius: f64) -> PaintShadow {
        PaintShadow {
            x,
            y,
            radius,
            color: "#000000AA".to_owned(),
        }
    }

    fn gradient(stops: Vec<PaintStop>) -> PaintInput {
        PaintInput {
            name: "Dawn".to_owned(),
            kind: PaintKind::LinearGradient,
            angle: None,
            repeat: None,
            shape: None,
            color: None,
            stops,
            shadows: Vec::new(),
            image_id: None,
            requires_subscription: None,
        }
    }

    #[test]
    fn names_and_tooltips() {
        assert_eq!(clean_cosmetic_name("  Dawn ").unwrap(), "Dawn");
        assert_eq!(clean_cosmetic_name(&"a".repeat(32)).unwrap().len(), 32);
        for bad in [
            "",
            "   ",
            &"a".repeat(33),
            "Da\u{202E}wn",
            "Da\u{200B}wn",
            "a\nb",
        ] {
            assert_eq!(
                clean_cosmetic_name(bad).unwrap_err().code,
                "bad_name",
                "{bad:?}"
            );
        }
        assert!(tooltip(&"t".repeat(64)).is_ok());
        // Optional: none or blank is the name; a given one is checked as before.
        assert_eq!(tooltip_or(None, "Owner").unwrap(), "Owner");
        assert_eq!(tooltip_or(Some("  "), "Owner").unwrap(), "Owner");
        assert_eq!(tooltip_or(Some(" Hi "), "Owner").unwrap(), "Hi");
        assert_eq!(
            tooltip_or(Some(&"t".repeat(65)), "Owner").unwrap_err().code,
            "bad_tooltip"
        );
        assert_eq!(tooltip(&"t".repeat(65)).unwrap_err().code, "bad_tooltip");
        assert_eq!(reason("line one\nline two").unwrap(), "line one\nline two");
        assert_eq!(reason("").unwrap_err().code, "bad_reason");
        assert_eq!(reason("a\u{2066}b").unwrap_err().code, "bad_reason");
        assert_eq!(optional_reason(None).unwrap(), None);
        assert_eq!(optional_reason(Some("  \n ")).unwrap(), None);
        assert_eq!(
            optional_reason(Some(" why ")).unwrap().as_deref(),
            Some("why")
        );
        assert_eq!(
            optional_reason(Some(&"r".repeat(501))).unwrap_err().code,
            "bad_reason"
        );
    }

    #[test]
    fn colours() {
        assert_eq!(color("#ff00aa").unwrap(), "#FF00AA");
        assert_eq!(color("#ff00aa80").unwrap(), "#FF00AA80");
        for bad in [
            "ff00aa",
            "#ff00a",
            "#ff00aa8",
            "#gg00aa",
            "red",
            "#ff00aa80ff",
            "",
        ] {
            assert_eq!(color(bad).unwrap_err().code, "bad_color", "{bad:?}");
        }
    }

    #[test]
    fn stops_are_two_to_ten_ascending_in_range() {
        assert!(stops(&[stop(0.0, "#000000"), stop(1.0, "#FFFFFF")]).is_ok());
        // Hard stops (two at the same place) are allowed.
        assert!(
            stops(&[
                stop(0.0, "#000000"),
                stop(0.5, "#111111"),
                stop(0.5, "#222222")
            ])
            .is_ok()
        );
        assert_eq!(
            stops(&[stop(0.0, "#000000")]).unwrap_err().code,
            "bad_stops"
        );
        let eleven: Vec<_> = (0..11)
            .map(|i| stop(f64::from(i) / 10.0, "#000000"))
            .collect();
        assert_eq!(stops(&eleven).unwrap_err().code, "bad_stops");
        assert_eq!(stops(&eleven[..10]).unwrap().len(), 10);
        for bad in [
            vec![stop(0.6, "#000000"), stop(0.4, "#000000")],
            vec![stop(-0.1, "#000000"), stop(1.0, "#000000")],
            vec![stop(0.0, "#000000"), stop(1.1, "#000000")],
            vec![stop(f64::NAN, "#000000"), stop(1.0, "#000000")],
        ] {
            assert_eq!(stops(&bad).unwrap_err().code, "bad_stops");
        }
        assert_eq!(
            stops(&[stop(0.0, "black"), stop(1.0, "#FFFFFF")])
                .unwrap_err()
                .code,
            "bad_color"
        );
        assert_eq!(
            stops(&[stop(0.0, "#abcdef"), stop(1.0, "#FFFFFF")]).unwrap()[0].color,
            "#ABCDEF"
        );
    }

    #[test]
    fn shadows_are_bounded() {
        assert_eq!(
            shadows(&[shadow(1.0, -2.0, 3.0)]).unwrap()[0].color,
            "#000000AA"
        );
        assert!(shadows(&vec![shadow(0.0, 0.0, 0.0); 4]).is_ok());
        assert_eq!(
            shadows(&vec![shadow(0.0, 0.0, 0.0); 5]).unwrap_err().code,
            "bad_shadows"
        );
        for bad in [
            shadow(17.0, 0.0, 1.0),
            shadow(0.0, -17.0, 1.0),
            shadow(0.0, 0.0, -1.0),
            shadow(0.0, 0.0, 17.0),
            shadow(f64::INFINITY, 0.0, 1.0),
        ] {
            assert_eq!(shadows(&[bad]).unwrap_err().code, "bad_shadows");
        }
    }

    #[test]
    fn paints_by_kind() {
        let ok = paint_input(&gradient(vec![stop(0.0, "#000000"), stop(1.0, "#ffffff")])).unwrap();
        assert_eq!(
            (ok.angle, ok.repeat, ok.shape),
            (90, false, PaintShape::Circle)
        );
        let mut wide = gradient(vec![stop(0.0, "#000000"), stop(1.0, "#ffffff")]);
        wide.angle = Some(361);
        assert_eq!(paint_input(&wide).unwrap_err().code, "bad_angle");
        wide.angle = Some(360);
        wide.color = Some("#12345".into());
        assert_eq!(paint_input(&wide).unwrap_err().code, "bad_color");
        wide.color = Some(String::new());
        assert_eq!(paint_input(&wide).unwrap().color, None);

        let mut with_image = gradient(vec![stop(0.0, "#000000"), stop(1.0, "#ffffff")]);
        with_image.image_id = Some(ids::to_text(ids::new_id()));
        assert_eq!(paint_input(&with_image).unwrap_err().code, "bad_image");

        let mut image = gradient(Vec::new());
        image.kind = PaintKind::Image;
        assert_eq!(paint_input(&image).unwrap_err().code, "bad_image");
        let id = ids::new_id();
        image.image_id = Some(ids::to_text(id));
        assert_eq!(paint_input(&image).unwrap().image_id, Some(id));
        image.stops = vec![stop(0.0, "#000000"), stop(1.0, "#ffffff")];
        assert_eq!(paint_input(&image).unwrap_err().code, "bad_stops");

        let mut short = gradient(vec![stop(0.0, "#000000")]);
        short.kind = PaintKind::RadialGradient;
        assert_eq!(paint_input(&short).unwrap_err().code, "bad_stops");
    }

    fn file(name: &str) -> EmoteFile {
        EmoteFile {
            name: name.into(),
            format: ImageFormat::Webp,
            scale: 1,
            width: 18,
            height: 18,
            size: 1,
            is_static: false,
            url: String::new(),
            mime: String::new(),
        }
    }

    #[test]
    fn badges_take_the_badge_limits() {
        let badge = picture_limits(CosmeticKind::Badge);
        assert_eq!(badge.max_bytes, 24 * 1024 * 1024);
        assert_eq!(
            (
                badge.max_frames,
                badge.max_duration_ms,
                badge.max_total_pixels
            ),
            (500, 10_000, 512 * 512 * 500)
        );
        // Paints take the same file and animation rules, with a wider side.
        let paint = picture_limits(CosmeticKind::Paint);
        assert_eq!(paint, Limits::paint());
        assert_eq!(paint.max_bytes, 8 * 1024 * 1024);
        assert_eq!(
            (
                paint.max_frames,
                paint.max_duration_ms,
                paint.max_total_pixels
            ),
            (500, 10_000, 512 * 512 * 500)
        );
    }

    #[test]
    fn badges_from_before_the_ladder_lack_sizes() {
        let old: Vec<_> = ["1x.webp", "2x.webp", "4x.webp"].map(file).into();
        assert!(lacks_sizes(CosmeticKind::Badge, &old));
        let ladder: Vec<_> = [
            "1x.webp", "2x.webp", "4x.webp", "128.webp", "256.webp", "512.webp",
        ]
        .map(file)
        .into();
        // A ladder without the original (made before it existed) is made again.
        assert!(lacks_sizes(CosmeticKind::Badge, &ladder));
        let full: Vec<_> = [
            "1x.webp",
            "2x.webp",
            "4x.webp",
            "128.webp",
            "256.webp",
            "512.webp",
            "original.webp",
        ]
        .map(file)
        .into();
        assert!(!lacks_sizes(CosmeticKind::Badge, &full));
        // An animated badge whose large sizes were too heavy to animate keeps their stills.
        let stills: Vec<_> = [
            "1x.webp",
            "2x.webp",
            "4x.webp",
            "128_static.webp",
            "256_static.webp",
            "512_static.webp",
            "original_static.webp",
        ]
        .map(file)
        .into();
        assert!(!lacks_sizes(CosmeticKind::Badge, &stills));
        // Not made yet is not lacking (that's `ready`).
        assert!(!lacks_sizes(CosmeticKind::Badge, &[]));
        // Paints from before 512 px lack it; with it, or its still, they don't.
        assert!(lacks_sizes(CosmeticKind::Paint, &old));
        let paint: Vec<_> = ["1x.webp", "2x.webp", "4x.webp", "512.webp"]
            .map(file)
            .into();
        assert!(!lacks_sizes(CosmeticKind::Paint, &paint));
        let still: Vec<_> = ["1x.webp", "2x.webp", "4x.webp", "512_static.webp"]
            .map(file)
            .into();
        assert!(!lacks_sizes(CosmeticKind::Paint, &still));
    }

    #[test]
    fn picture_sizes() {
        assert!(check_dimensions(CosmeticKind::Badge, 72, 72).is_ok());
        assert!(check_dimensions(CosmeticKind::Badge, 128, 128).is_ok());
        assert_eq!(
            check_dimensions(CosmeticKind::Badge, 36, 36)
                .unwrap_err()
                .code,
            "bad_dimensions"
        );
        assert_eq!(
            check_dimensions(CosmeticKind::Badge, 100, 72)
                .unwrap_err()
                .code,
            "bad_dimensions"
        );
        assert!(check_dimensions(CosmeticKind::Paint, 512, 64).is_ok());
        assert!(check_dimensions(CosmeticKind::Paint, 64, 63).is_err());
        // Up to 8:1 wide, any taller.
        assert!(check_dimensions(CosmeticKind::Paint, 4096, 512).is_ok());
        assert!(check_dimensions(CosmeticKind::Paint, 512, 512).is_ok());
        assert!(check_dimensions(CosmeticKind::Paint, 100, 400).is_ok());
        assert_eq!(
            check_dimensions(CosmeticKind::Paint, 513, 64)
                .unwrap_err()
                .code,
            "bad_dimensions"
        );
    }

    #[test]
    fn lookups_take_digits_once() {
        let got = user_ids(&[
            "1".into(),
            " 2 ".into(),
            "1".into(),
            "x".into(),
            String::new(),
        ])
        .unwrap();
        assert_eq!(got, ["1", "2"]);
        let many: Vec<String> = (0..101).map(|i| i.to_string()).collect();
        assert_eq!(user_ids(&many).unwrap_err().code, "too_many");
    }

    #[test]
    fn picks() {
        let id = ids::new_id();
        assert_eq!(picked(Some(id), &Pick::Keep).unwrap(), Some(id));
        assert_eq!(picked(Some(id), &Pick::Clear).unwrap(), None);
        assert_eq!(picked(Some(id), &Pick::Set(String::new())).unwrap(), None);
        assert_eq!(
            picked(None, &Pick::Set(ids::to_text(id))).unwrap(),
            Some(id)
        );
        assert_eq!(
            picked(None, &Pick::Set("nope".into())).unwrap_err().code,
            "not_found"
        );
    }

    #[test]
    fn studio_history_takes_a_short_list_of_objects() {
        assert_eq!(check_studio_history("[]").unwrap(), json!([]));
        assert!(check_studio_history(r#"[{"seed": 4, "locked": true}]"#).is_ok());
        for text in ["", "{}", "[1]", r#"["a"]"#, "[{]", "null"] {
            assert_eq!(
                check_studio_history(text).unwrap_err().code,
                "bad_studio_history",
                "{text}"
            );
        }
        let many = format!("[{}]", vec!["{}"; STUDIO_HISTORY_MAX_ENTRIES + 1].join(","));
        assert_eq!(
            check_studio_history(&many).unwrap_err().code,
            "bad_studio_history"
        );
        let big = format!(r#"[{{"x": "{}"}}]"#, "a".repeat(STUDIO_HISTORY_MAX_BYTES));
        assert_eq!(
            check_studio_history(&big).unwrap_err().code,
            "bad_studio_history"
        );
    }
}
