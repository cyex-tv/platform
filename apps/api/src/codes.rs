//! Redeem codes (ADR 0016, ADR 0047). Staff with `codes.manage` make one custom code or a batch of
//! up to 1000 generated ones. A code gives any mix of a shop item's cosmetics, chosen badges and
//! paints, event sets (ADR 0044) and days of subscription. Generated codes are shown in full in
//! the answer that makes them; they are looked up by their sha256 (plus a hint of their last
//! characters, so staff can tell them apart, see [`hint`]), and from ADR 0059 on also kept sealed with the
//! server key (`CYEX_TV_CODES_KEY`) so staff with `codes.reveal` can see them again. Anyone signed
//! in redeems a code; entitlements get source `code`.
//!
//! Codes are one string of 6 to 12 characters without dashes or spaces (ADR 0059); older codes
//! with dashes and up to 44 characters still redeem, however they are typed.
//!
//! A batch can start later, expire, and cap uses per code, over the batch and per account.
//!
//! Subscription days (ADR 0055): a code that gives them opens a 0$ checkout of the monthly
//! plan with a free trial of those days, and gives everything when the provider says the trial
//! started; the subscription then renews at the regular price unless it was cancelled. Only a batch
//! made with `skipCheckout` (staff with `subscriptions.grant`) gives its days at once. The use is
//! held for [`HOLD_MINUTES`] meanwhile (ADR 0110).
//!
//! Guessing is held back three ways: generated codes carry at least 6 random characters of 31
//! (29.7 bits), 10 by default without a prefix (49.5 bits) and 8 after a prefix (39.6 bits, up
//! to the 12-character cap), and the hint never shows more than the random characters past those
//! 6; tries are limited per account; and wrong codes lock an
//! account (5 in 15 minutes) and an IP (20 in 15 minutes) out for the rest of that window. A try
//! is counted before its code is looked up, and the count is given back when the code exists. A
//! request whose IP isn't known can't redeem (it would share one lockout with every other such
//! request). Codes are looked up by their sha256, so no comparison of the code itself takes place.

use std::collections::HashSet;

use axum::http::StatusCode;
use chrono::{DateTime, Duration, SubsecRound, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::codes::{self as db, BatchRow, CodeRow, NewBatch, NewCode, RedemptionRow};
use cyex_tv_db::polar_subscriptions as polar_db;
use cyex_tv_db::shop as shop_db;
use cyex_tv_db::subscriptions as subs;
use cyex_tv_db::{ids, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    CodeBatch, CodeBatchInput, CodeBatchPage, CodeBatchStatus, CodeCheckout, CodeRedemption,
    CodeRedemptionPage, CodeRedemptionStatus, CosmeticKind, CreatedCodeBatch, RedeemCodeEntry,
    RedeemCodeEntryPage, RedeemResult, RevealedCode, RevealedCodePage,
};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::cosmetics::summary;
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::merchant::Merchant;
use crate::shop::{
    Cosmetics, bundle, check_exist, limited, paging, provider_error, staff_rate_limited, timestamp,
};
use crate::state::AppState;
use crate::views::time;

pub const BATCH_MAX: u32 = 1000;
pub const USES_MAX: u32 = 1_000_000;
/// Characters of a code, generated or custom, prefix included: 6 to 12 (ADR 0059). Without a
/// length a code has 10, or its prefix and [`RANDOM_AFTER_PREFIX`] more, up to 12.
pub const LENGTH_MIN: u32 = 6;
pub const LENGTH_MAX: u32 = 12;
pub const LENGTH_DEFAULT: u32 = 10;
/// Random characters a generated code keeps at least, whatever its prefix.
pub const RANDOM_MIN: u32 = 6;
/// Random characters after a prefix when no length is given (capped by [`LENGTH_MAX`]).
pub const RANDOM_AFTER_PREFIX: u32 = 8;
/// How many times a batch makes its clashing codes again before it gives up.
const CLASH_ROUNDS: usize = 8;
/// The longest prefix: it leaves [`RANDOM_MIN`] random characters in the longest code.
pub const PREFIX_MAX: usize = (LENGTH_MAX - RANDOM_MIN) as usize;
/// What redeeming accepts once normalized: codes made before ADR 0059 had 4 to 44 characters
/// (a custom code of 4, a 12-character prefix before 32 random ones).
const NORMALIZED_MIN: usize = 4;
const NORMALIZED_MAX: usize = 44;
pub const ACCOUNT_LIMIT_MAX: u32 = 1000;
pub const NOTE_MAX: usize = 500;
pub const DAYS_MAX: u32 = 3650;
/// The most days a new code that starts a free trial gives: the shortest limit of the providers a
/// checkout can go to.
pub const TRIAL_DAYS_MAX: u32 = crate::stripe::TRIAL_DAYS_MAX;
/// How long a redeem that needs a checkout holds its use, from its start (ADR 0110).
pub const HOLD_MINUTES: i64 = db::HOLD_WINDOW_MINUTES;
/// A held checkout is handed out only while more than this much of its time is left.
const HOLD_MARGIN_MINUTES: i64 = 1;
/// The readable alphabet of generated codes: no 0, 1, I, L or O, which people mix up.
pub const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

// Codes (pure, unit-tested below)

/// A new code of `length` characters: the prefix, then random characters from [`ALPHABET`], one
/// string without dashes (`GIFTK7PX2Q`). The caller keeps `length - prefix` at [`RANDOM_MIN`] or
/// more ([`batch_input`] does).
pub fn generate(prefix: &str, length: usize) -> String {
    let random = length.saturating_sub(prefix.len());
    let mut body = Vec::with_capacity(random);
    let mut bytes = [0u8; 64];
    while body.len() < random {
        getrandom::fill(&mut bytes).expect("the OS random source is available");
        // Rejection sampling: 248 = 31 * 8, so every character is equally likely.
        for b in bytes {
            if b < 248 && body.len() < random {
                body.push(ALPHABET[usize::from(b % 31)]);
            }
        }
    }
    format!("{prefix}{}", std::str::from_utf8(&body).unwrap_or_default())
}

/// How a code is compared: upper case, no spaces or dashes, and the letters people mistake for
/// digits read as those (O as 0, I and L as 1). `None` when it can't be a code.
pub fn normalize(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c.to_ascii_uppercase() {
            ' ' | '-' | '\t' => {}
            'O' => out.push('0'),
            'I' | 'L' => out.push('1'),
            c if c.is_ascii_uppercase() || c.is_ascii_digit() => out.push(c),
            _ => return None,
        }
    }
    let len = out.len();
    (NORMALIZED_MIN..=NORMALIZED_MAX)
        .contains(&len)
        .then_some(out)
}

pub fn hash(normalized: &str) -> [u8; 32] {
    Sha256::digest(normalized.as_bytes()).into()
}

/// What staff see of a generated code: up to its last four characters, but never more than leave
/// [`RANDOM_MIN`] random ones hidden (`random - 6`), so a short code doesn't give itself away. With
/// none to show it is the prefix and "…" (ADR 0059).
pub fn hint(code: &str, prefix: &str) -> String {
    let chars: Vec<char> = code.chars().filter(char::is_ascii_alphanumeric).collect();
    let random = chars.len().saturating_sub(prefix.len());
    let shown = random.saturating_sub(RANDOM_MIN as usize).min(4);
    if shown == 0 {
        return format!("{prefix}…");
    }
    format!(
        "…{}",
        chars[chars.len() - shown..].iter().collect::<String>()
    )
}

/// A code as the audit log shows it: only how it starts.
fn masked(code: &str) -> String {
    code.chars().take(2).chain(['…']).collect()
}

/// The length of a generated code when none is given: 10 without a prefix, else the prefix and 8
/// random characters, up to 12 (never fewer than 6 random: a prefix is at most 6).
pub fn default_length(prefix: &str) -> u32 {
    if prefix.is_empty() {
        LENGTH_DEFAULT
    } else {
        (prefix.len() as u32 + RANDOM_AFTER_PREFIX).min(LENGTH_MAX)
    }
}

/// A prefix: up to 6 letters or digits, upper-cased; empty is allowed (ADR 0047, ADR 0059).
pub fn prefix(raw: &str) -> ApiResult<String> {
    let p = raw.trim().to_ascii_uppercase();
    if p.len() > PREFIX_MAX || !p.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(bad(
            "bad_prefix",
            "Prefixes must be up to 6 letters or digits.",
        ));
    }
    Ok(p)
}

/// A custom code as typed: 6 to 12 letters or digits, one string, upper-cased (ADR 0059).
/// Returns it, and its normalized form.
pub fn custom_code(raw: &str) -> ApiResult<(String, String)> {
    let c = raw.trim().to_ascii_uppercase();
    let ok = (LENGTH_MIN as usize..=LENGTH_MAX as usize).contains(&c.len())
        && c.bytes().all(|b| b.is_ascii_alphanumeric());
    let normalized = ok.then(|| normalize(&c)).flatten();
    match normalized {
        Some(n) => Ok((c, n)),
        None => Err(bad(
            "bad_custom_code",
            "A custom code must be 6 to 12 letters or digits, without spaces or dashes.",
        )),
    }
}

pub fn batch_name(raw: &str) -> ApiResult<String> {
    let n = raw.trim();
    let len = n.chars().count();
    if len == 0 || len > 64 || text::has_unsafe(n, false) {
        return Err(bad("bad_name", "Names must be 1 to 64 characters."));
    }
    Ok(n.to_owned())
}

/// A batch's input, checked: everything but whether its cosmetics, item and events exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedBatch {
    pub name: String,
    pub prefix: String,
    /// A custom code: as typed, and normalized.
    pub custom: Option<(String, String)>,
    pub count: u32,
    pub length: u32,
    pub uses_per_code: u32,
    pub max_uses: Option<u32>,
    pub per_account_limit: Option<u32>,
    pub starts_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub note: String,
    pub subscription_days: Option<u32>,
    pub skip_checkout: bool,
    /// Whether a trial code's subscription renews after the trial (ADR 0056).
    pub auto_renew: bool,
    pub item_id: Option<Uuid>,
    pub bundle: Vec<(CosmeticKind, Uuid)>,
}

fn in_range(v: Option<u32>, max: u32, code: &'static str, message: &str) -> ApiResult<Option<u32>> {
    match v {
        Some(n) if n == 0 || n > max => Err(bad(code, message)),
        other => Ok(other),
    }
}

pub fn batch_input(input: &CodeBatchInput, now: DateTime<Utc>) -> ApiResult<CheckedBatch> {
    let name = batch_name(&input.name)?;
    let custom = input
        .code
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .map(custom_code)
        .transpose()?;
    let prefix = if custom.is_some() {
        String::new()
    } else {
        prefix(&input.prefix)?
    };
    if input.count == 0 || input.count > BATCH_MAX {
        return Err(bad("bad_count", "A batch has 1 to 1000 codes."));
    }
    if custom.is_some() && input.count != 1 {
        return Err(bad(
            "bad_custom_code",
            "A custom code is one code: make the count 1.",
        ));
    }
    let length = input.length.unwrap_or_else(|| default_length(&prefix));
    if !(LENGTH_MIN..=LENGTH_MAX).contains(&length) {
        return Err(bad("bad_length", "Codes have 6 to 12 characters."));
    }
    if custom.is_none() && prefix.len() as u32 + RANDOM_MIN > length {
        return Err(bad(
            "bad_prefix",
            "The prefix must leave at least 6 random characters: make the code longer or the prefix shorter.",
        ));
    }
    let uses_per_code = input.uses_per_code.unwrap_or(1);
    if uses_per_code == 0 || uses_per_code > USES_MAX {
        return Err(bad("bad_uses", "A code can be used 1 to 1.000.000 times."));
    }
    let max_uses = in_range(
        input.max_uses,
        USES_MAX,
        "bad_max_uses",
        "Total uses must be 1 to 1.000.000, or empty for no total limit.",
    )?;
    let per_account_limit = in_range(
        input.per_account_limit,
        ACCOUNT_LIMIT_MAX,
        "bad_account_limit",
        "One account may redeem 1 to 1.000 codes of a batch, or leave it empty.",
    )?;
    let starts_at = timestamp(input.starts_at.as_deref())?;
    let expires_at = timestamp(input.expires_at.as_deref())?;
    if starts_at.is_some_and(|t| t < now - Duration::seconds(60)) {
        return Err(bad(
            "bad_window",
            "The start is in the past. Pick a later time, or leave it empty to start now.",
        ));
    }
    if expires_at.is_some_and(|t| t <= now) {
        return Err(bad("bad_time", "Expiration time must be in the future."));
    }
    if let (Some(from), Some(to)) = (starts_at, expires_at)
        && to <= from
    {
        return Err(bad("bad_window", "The expiry must be after the start."));
    }
    let note = input.note.as_deref().unwrap_or("").trim().to_owned();
    if note.chars().count() > NOTE_MAX || text::has_unsafe(&note, true) {
        return Err(bad("bad_note", "Notes are up to 500 characters."));
    }
    let subscription_days = in_range(
        input.subscription_days,
        DAYS_MAX,
        "bad_days",
        "A code gives 1 to 3.650 days of subscription.",
    )?;
    let skip_checkout = input.skip_checkout.unwrap_or(false);
    if skip_checkout && subscription_days.is_none() {
        return Err(bad(
            "bad_skip_checkout",
            "Skipping the checkout is for codes that give subscription days.",
        ));
    }
    if !skip_checkout && subscription_days.is_some_and(|d| d > TRIAL_DAYS_MAX) {
        return Err(bad(
            "bad_days",
            "A code that starts a free trial gives 1 to 730 days.",
        ));
    }
    let auto_renew = input.auto_renew.unwrap_or(true);
    if !auto_renew && (subscription_days.is_none() || skip_checkout) {
        return Err(bad(
            "bad_auto_renew",
            "Turning renewal off is for codes that start a free trial of the subscription.",
        ));
    }
    let item_id = input
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(parse_id)
        .transpose()?;
    let bundle = bundle(
        &input.badge_ids,
        &input.paint_ids,
        item_id.is_some() || !input.event_ids.is_empty() || subscription_days.is_some(),
    )?;
    Ok(CheckedBatch {
        name,
        prefix,
        custom,
        count: input.count,
        length,
        uses_per_code,
        max_uses,
        per_account_limit,
        starts_at,
        expires_at,
        note,
        subscription_days,
        skip_checkout,
        auto_renew,
        item_id,
        bundle,
    })
}

/// Where a batch stands at `now`.
pub fn status(b: &BatchRow, now: DateTime<Utc>) -> CodeBatchStatus {
    if b.disabled_at.is_some() {
        CodeBatchStatus::Disabled
    } else if b.expires_at.is_some_and(|t| t <= now) {
        CodeBatchStatus::Expired
    } else if b.starts_at.is_some_and(|t| t > now) {
        CodeBatchStatus::Scheduled
    } else if b.max_uses.is_some_and(|m| b.redemptions >= i64::from(m))
        || b.redemptions >= i64::from(b.uses_per_code) * i64::from(b.code_count)
    {
        CodeBatchStatus::UsedUp
    } else {
        CodeBatchStatus::Active
    }
}

/// Why a code can't be redeemed now, before anything about the caller: off, not started,
/// expired.
pub fn closed(batch: &BatchRow, code: &CodeRow, now: DateTime<Utc>) -> Option<ApiError> {
    if batch.disabled_at.is_some() || code.disabled_at.is_some() {
        return Some(conflict("code_disabled", "That code has been disabled."));
    }
    if batch.starts_at.is_some_and(|t| t > now) {
        return Some(conflict("code_not_started", "That code doesn't work yet."));
    }
    if batch.expires_at.is_some_and(|t| t <= now) {
        return Some(conflict("code_expired", "That code has expired."));
    }
    None
}

/// Every use left is held by a checkout that isn't finished.
fn held_by_checkout() -> ApiError {
    conflict(
        "code_held",
        "A checkout for this code is still being finished. If that was you, give it a few minutes. Otherwise the code is free again soon.",
    )
}

/// Whether the limits leave room for the caller (their own hold of this code aside).
pub fn over_limits(batch: &BatchRow, usage: db::Usage) -> Option<ApiError> {
    let full = |code: i64, all: i64| {
        code >= i64::from(batch.uses_per_code)
            || batch.max_uses.is_some_and(|m| all >= i64::from(m))
    };
    if full(usage.code_done, usage.batch_done) {
        return Some(conflict(
            "code_used_up",
            "That code has reached its redemption limit.",
        ));
    }
    if batch
        .per_account_limit
        .is_some_and(|m| usage.account >= i64::from(m))
    {
        return Some(conflict(
            "code_limit_reached",
            "You've redeemed as many codes of this kind as you can.",
        ));
    }
    full(usage.code, usage.batch).then(held_by_checkout)
}

// Views

async fn batch_views(conn: &mut PgConnection, rows: &[BatchRow]) -> ApiResult<Vec<CodeBatch>> {
    let ids_: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let bundles = db::batch_bundles(conn, &ids_).await.map_err(db_error)?;
    let events = cyex_tv_db::events::batch_events(conn, &ids_)
        .await
        .map_err(db_error)?;
    let people: Vec<Uuid> = rows.iter().filter_map(|r| r.created_by).collect();
    let summaries = reads::summaries(conn, &people).await.map_err(db_error)?;
    let now = Utc::now();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let item_name = match r.item_id {
            Some(id) => shop_db::get_item(conn, id)
                .await
                .map_err(db_error)?
                .map(|i| i.name),
            None => None,
        };
        let custom_code = if r.custom {
            sqlx::query_scalar::<_, String>(
                "SELECT hint FROM redeem_codes WHERE batch_id = $1 ORDER BY id LIMIT 1",
            )
            .bind(r.id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(sqlx_error)?
        } else {
            None
        };
        let bundle = bundles.get(&r.id).cloned().unwrap_or_default();
        let of = |k: CosmeticKind| {
            bundle
                .iter()
                .filter(|(kind, _)| *kind == k)
                .map(|(_, id)| ids::to_text(*id))
                .collect()
        };
        out.push(CodeBatch {
            id: ids::to_text(r.id),
            name: r.name.clone(),
            prefix: r.prefix.clone(),
            item_id: r.item_id.map(ids::to_text),
            item_name,
            badge_ids: of(CosmeticKind::Badge),
            paint_ids: of(CosmeticKind::Paint),
            event_ids: events
                .get(&r.id)
                .map(|e| e.iter().map(|id| ids::to_text(*id)).collect())
                .unwrap_or_default(),
            code_count: u32::try_from(r.code_count).unwrap_or(0),
            uses_per_code: u32::try_from(r.uses_per_code).unwrap_or(0),
            redemptions: u64::try_from(r.redemptions).unwrap_or(0),
            expires_at: r.expires_at.map(time),
            disabled_at: r.disabled_at.map(time),
            created_by: r.created_by.map(|c| summary(&summaries, c)),
            created_at: time(r.created_at),
            custom: r.custom,
            custom_code,
            code_length: u32::try_from(r.code_length).unwrap_or(0),
            max_uses: r.max_uses.and_then(|m| u32::try_from(m).ok()),
            per_account_limit: r.per_account_limit.and_then(|m| u32::try_from(m).ok()),
            starts_at: r.starts_at.map(time),
            note: r.note.clone(),
            subscription_days: r.subscription_days.and_then(|d| u32::try_from(d).ok()),
            skip_checkout: r.skip_checkout,
            auto_renew: r.auto_renew,
            pending: u64::try_from(r.pending).unwrap_or(0),
            disabled_codes: u64::try_from(r.disabled_codes).unwrap_or(0),
            status: status(r, now),
        });
    }
    Ok(out)
}

async fn one_batch(conn: &mut PgConnection, row: &BatchRow) -> ApiResult<CodeBatch> {
    batch_views(conn, std::slice::from_ref(row))
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

fn code_view(r: &db::CodeListRow) -> RedeemCodeEntry {
    RedeemCodeEntry {
        id: ids::to_text(r.id),
        hint: r.hint.clone(),
        uses: u32::try_from(r.uses).unwrap_or(0),
        pending: u32::try_from(r.pending).unwrap_or(0),
        disabled_at: r.disabled_at.map(time),
        created_at: time(r.created_at),
        revealable: r.revealable,
    }
}

// Staff

/// Seeing batches and codes: `codes.manage`, `codes.view`, or either write permission.
async fn require_view(conn: &mut sqlx::PgConnection, caller: &Caller) -> ApiResult<()> {
    require_any(
        conn,
        caller,
        &[
            permissions::CODES_MANAGE,
            permissions::CODES_VIEW,
            permissions::CODES_CREATE,
            permissions::CODES_DISABLE,
            permissions::CODES_REVEAL,
            permissions::CODES_DELETE,
        ],
    )
    .await
}

/// `count` generated codes that clash neither with each other nor with any code there is: those
/// that do are made again, for up to [`CLASH_ROUNDS`] rounds (ADR 0059). Short codes with a long
/// prefix have the fewest to choose from; if a round still clashes the batch answers `code_taken`.
async fn fresh_codes(
    conn: &mut PgConnection,
    prefix: &str,
    length: u32,
    count: u32,
) -> ApiResult<Vec<String>> {
    fresh_codes_with(conn, count, || generate(prefix, length as usize)).await
}

/// [`fresh_codes`] with its generator given, so a test can make it clash.
#[doc(hidden)]
pub async fn fresh_codes_with(
    conn: &mut PgConnection,
    count: u32,
    mut make: impl FnMut() -> String,
) -> ApiResult<Vec<String>> {
    let mut seen = HashSet::new();
    let mut codes: Vec<String> = Vec::with_capacity(count as usize);
    for _ in 0..CLASH_ROUNDS {
        let mut tries = 0usize;
        while codes.len() < count as usize && tries < count as usize * 4 + 16 {
            tries += 1;
            let code = make();
            if seen.insert(normalize(&code).unwrap_or_default()) {
                codes.push(code);
            }
        }
        let hashes: Vec<[u8; 32]> = codes
            .iter()
            .map(|c| hash(&normalize(c).unwrap_or_default()))
            .collect();
        let taken: HashSet<[u8; 32]> = db::taken_hashes(conn, &hashes)
            .await
            .map_err(db_error)?
            .into_iter()
            .collect();
        // A clashing code stays in `seen`, so it isn't drawn again.
        codes.retain(|c| !taken.contains(&hash(&normalize(c).unwrap_or_default())));
        if codes.len() == count as usize {
            return Ok(codes);
        }
    }
    Err(conflict(
        "code_taken",
        "Couldn't make enough new codes: make them longer or the prefix shorter.",
    ))
}

/// Makes a batch and answers with its codes in plain text, the only time generated ones are
/// shown.
pub async fn create_batch(
    state: &AppState,
    caller: &Caller,
    input: &CodeBatchInput,
) -> ApiResult<CreatedCodeBatch> {
    let checked = batch_input(input, Utc::now())?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::CODES_MANAGE, permissions::CODES_CREATE],
    )
    .await?;
    if checked.skip_checkout {
        // Days without Polar's checkout are a permission of their own (ADR 0055).
        require_any(&mut conn, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    }
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let mut item_days = None;
    if let Some(item) = checked.item_id {
        let item = shop_db::get_item(&mut tx, item)
            .await
            .map_err(db_error)?
            .filter(|i| i.deleted_at.is_none())
            .ok_or_else(|| bad("bad_item", "No shop item found with that ID."))?;
        item_days = item.subscription_days;
    }
    if item_days.is_some() {
        // The item's days come without a payment here, like days that skip the checkout.
        require_any(&mut tx, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    }
    check_exist(&mut tx, &checked.bundle).await?;
    let events = crate::event_sets::existing(&mut tx, &input.event_ids).await?;
    let taken = || conflict("code_taken", "That code exists already. Pick another.");
    let revealable = checked.custom.is_none() && state.codes_key.is_some();
    let (codes, new_codes) = match &checked.custom {
        Some((shown, normalized)) => {
            let h = hash(normalized);
            if db::code_taken(&mut tx, &h).await.map_err(db_error)? {
                return Err(taken());
            }
            (
                vec![shown.clone()],
                // A custom code is on its batch as typed (`hint`): nothing to seal.
                vec![NewCode {
                    id: ids::new_id(),
                    hash: h,
                    hint: shown.clone(),
                    sealed: None,
                }],
            )
        }
        None => {
            let codes =
                fresh_codes(&mut tx, &checked.prefix, checked.length, checked.count).await?;
            let key = state.codes_key.as_deref();
            let new_codes = codes
                .iter()
                .map(|c| {
                    let id = ids::new_id();
                    NewCode {
                        id,
                        hash: hash(&normalize(c).unwrap_or_default()),
                        hint: hint(c, &checked.prefix),
                        sealed: key.map(|k| k.seal(id, c)),
                    }
                })
                .collect();
            (codes, new_codes)
        }
    };
    let as_i32 = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
    let row = db::create_batch(
        &mut tx,
        &NewBatch {
            name: &checked.name,
            prefix: &checked.prefix,
            item_id: checked.item_id,
            uses_per_code: as_i32(checked.uses_per_code),
            expires_at: checked.expires_at,
            created_by: Some(caller.account_id),
            custom: checked.custom.is_some(),
            code_length: as_i32(checked.length),
            max_uses: checked.max_uses.map(as_i32),
            per_account_limit: checked.per_account_limit.map(as_i32),
            starts_at: checked.starts_at,
            note: &checked.note,
            subscription_days: checked.subscription_days.map(as_i32),
            // Kept with the batch: what its codes give doesn't change with the item.
            item_subscription_days: item_days,
            skip_checkout: checked.skip_checkout,
            no_auto_renew: !checked.auto_renew,
        },
        &checked.bundle,
        &new_codes,
    )
    .await
    .map_err(|err| match err {
        cyex_tv_db::DbError::CodeTaken => taken(),
        other => db_error(other),
    })?;
    cyex_tv_db::events::link_batch(&mut tx, row.id, &events)
        .await
        .map_err(db_error)?;
    let batch = one_batch(&mut tx, &row).await?;
    // Never a code itself: a custom one, which the batch carries, only by how it starts.
    let mut logged = batch.clone();
    logged.custom_code = logged.custom_code.as_deref().map(masked);
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("code_batch.created", "code_batch", &ids::to_text(row.id)).change(
            None,
            Some(serde_json::to_value(&logged).unwrap_or_default()),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(CreatedCodeBatch {
        batch,
        codes,
        revealable,
    })
}

/// Closes the Stripe checkouts still open for a batch's codes, or for one of them: they were turned
/// off. One finished before it is closed still gives the code.
async fn close_open_checkouts(
    tx: &mut PgConnection,
    batch: Uuid,
    code: Option<Uuid>,
) -> ApiResult<()> {
    let open: Vec<String> = db::open_checkouts_of(tx, batch, code)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|(_, checkout)| checkout)
        .collect();
    polar_db::queue_close_checkouts(tx, &open)
        .await
        .map_err(db_error)?;
    Ok(())
}

/// Stops every code of a batch from working.
pub async fn disable_batch(state: &AppState, caller: &Caller, id: &str) -> ApiResult<CodeBatch> {
    set_batch_disabled(state, caller, id, true).await
}

/// Lets a disabled batch's codes work again (each code turned off on its own stays off).
pub async fn enable_batch(state: &AppState, caller: &Caller, id: &str) -> ApiResult<CodeBatch> {
    set_batch_disabled(state, caller, id, false).await
}

async fn set_batch_disabled(
    state: &AppState,
    caller: &Caller,
    id: &str,
    disabled: bool,
) -> ApiResult<CodeBatch> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::CODES_MANAGE, permissions::CODES_DISABLE],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if db::get_batch(&mut tx, id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(not_found());
    }
    let changed = if disabled {
        db::disable_batch(&mut tx, id, Some(caller.account_id)).await
    } else {
        db::enable_batch(&mut tx, id).await
    }
    .map_err(db_error)?;
    if changed {
        if disabled {
            close_open_checkouts(&mut tx, id, None).await?;
        }
        let action = if disabled {
            "code_batch.disabled"
        } else {
            "code_batch.enabled"
        };
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new(action, "code_batch", &ids::to_text(id))
                .change(None, Some(json!({ "disabled": disabled }))),
        )
        .await?;
    }
    let row = db::get_batch(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let out = one_batch(&mut tx, &row).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Deletes a disabled batch for good, with its codes and who used them; what people got stays
/// theirs, and a code that was used can't be made again (ADR 0107). A checkout open for one of them
/// doesn't stop it: it is closed, and one finished just before still gives its free days
/// ([`trial_completed`]). Needs `codes.delete`.
pub async fn delete_batch(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::CODES_DELETE]).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let batch = db::get_batch(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    // Nobody can start a checkout from here on, and the ones still open are closed.
    db::lock_all_of_batch(&mut tx, id).await.map_err(db_error)?;
    close_open_checkouts(&mut tx, id, None).await?;
    if !db::delete_batch(&mut tx, id).await.map_err(db_error)? {
        return Err(conflict(
            "codes_active",
            "Disable these codes before deleting them.",
        ));
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("code_batch.deleted", "code_batch", &ids::to_text(id)).change(
            Some(json!({
                "name": batch.name,
                "codes": batch.code_count,
                "redemptions": batch.redemptions,
            })),
            None,
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// Turns one code off (revokes it) or back on. Its past uses and what they gave stay.
pub async fn set_code_disabled(
    state: &AppState,
    caller: &Caller,
    id: &str,
    disabled: bool,
) -> ApiResult<RedeemCodeEntry> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::CODES_MANAGE, permissions::CODES_DISABLE],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::lock_code_by_id(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let after = db::set_code_disabled(&mut tx, id, disabled, Some(caller.account_id))
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if before.disabled_at.is_some() != disabled {
        if disabled {
            close_open_checkouts(&mut tx, after.batch_id, Some(id)).await?;
        }
        // The hint of a custom code is the code itself; a generated one's leaves most of it out.
        let hint = if after.hint.contains('…') {
            after.hint.clone()
        } else {
            masked(&after.hint)
        };
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new(
                if disabled {
                    "code.disabled"
                } else {
                    "code.enabled"
                },
                "code_batch",
                &ids::to_text(after.batch_id),
            )
            .change(
                None,
                Some(json!({ "code_id": ids::to_text(id), "hint": hint, "disabled": disabled })),
            ),
        )
        .await?;
    }
    let (rows, _) = db::codes_of(&mut tx, after.batch_id, i64::MAX, 0)
        .await
        .map_err(db_error)?;
    let row = rows
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(ApiError::internal)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(code_view(&row))
}

pub async fn batches(
    state: &AppState,
    caller: &Caller,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<CodeBatchPage> {
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_view(&mut conn, caller).await?;
    let (rows, total) = db::batches(&mut conn, limit, offset)
        .await
        .map_err(db_error)?;
    Ok(CodeBatchPage {
        items: batch_views(&mut conn, &rows).await?,
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// One batch, or none.
pub async fn batch(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Option<CodeBatch>> {
    let mut conn = errors::conn(state).await?;
    require_view(&mut conn, caller).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    match db::get_batch(&mut conn, id).await.map_err(db_error)? {
        Some(row) => Ok(Some(one_batch(&mut conn, &row).await?)),
        None => Ok(None),
    }
}

/// The codes of a batch: their hints, uses and whether each is off.
pub async fn codes(
    state: &AppState,
    caller: &Caller,
    batch_id: &str,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<RedeemCodeEntryPage> {
    let batch_id = parse_id(batch_id)?;
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_view(&mut conn, caller).await?;
    let (rows, total) = db::codes_of(&mut conn, batch_id, limit, offset)
        .await
        .map_err(db_error)?;
    Ok(RedeemCodeEntryPage {
        items: rows.iter().map(code_view).collect(),
        total: u64::try_from(total).unwrap_or(0),
    })
}

fn reveal_unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "reveal_unavailable",
        "Codes can't be shown: the server has no codes key.",
    )
}

/// A page of a batch's codes in full, for staff with `codes.reveal` (ADR 0059), in the order of
/// [`codes`]. A code made before codes were kept, or one the server's key doesn't open, has none.
/// Audited (`code_batch.codes_revealed`, with how many were shown, never the codes).
pub async fn reveal(
    state: &AppState,
    caller: &Caller,
    batch_id: &str,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<RevealedCodePage> {
    let batch_id = parse_id(batch_id)?;
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::CODES_REVEAL]).await?;
    let key = state.codes_key.as_deref().ok_or_else(reveal_unavailable)?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if db::get_batch(&mut tx, batch_id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(not_found());
    }
    let (rows, total) = db::sealed_codes_of(&mut tx, batch_id, limit, offset)
        .await
        .map_err(db_error)?;
    let items: Vec<RevealedCode> = rows
        .iter()
        .map(|r| RevealedCode {
            id: ids::to_text(r.id),
            hint: r.hint.clone(),
            code: r.code_sealed.as_deref().and_then(|s| key.open(r.id, s)),
        })
        .collect();
    let shown = items.iter().filter(|c| c.code.is_some()).count();
    let unreadable = rows
        .iter()
        .zip(&items)
        .filter(|(r, c)| r.code_sealed.is_some() && c.code.is_none())
        .count();
    if unreadable > 0 {
        tracing::warn!(
            batch = %ids::to_text(batch_id),
            unreadable,
            "sealed redeem codes didn't open with the configured CYEX_TV_CODES_KEY"
        );
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            "code_batch.codes_revealed",
            "code_batch",
            &ids::to_text(batch_id),
        )
        .change(
            None,
            Some(json!({ "shown": shown, "offset": offset, "limit": limit })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(RevealedCodePage {
        items,
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// Who redeemed a batch's codes (and whose checkout is open now), newest first.
pub async fn redemptions(
    state: &AppState,
    caller: &Caller,
    batch_id: &str,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<CodeRedemptionPage> {
    let batch_id = parse_id(batch_id)?;
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    require_view(&mut conn, caller).await?;
    let (rows, total) = db::batch_redemptions(&mut conn, batch_id, limit, offset)
        .await
        .map_err(db_error)?;
    let people: Vec<Uuid> = rows.iter().map(|r| r.account_id).collect();
    let summaries = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?;
    Ok(CodeRedemptionPage {
        items: rows
            .iter()
            .map(|r| CodeRedemption {
                code_id: ids::to_text(r.code_id),
                code_hint: r.hint.clone(),
                account: summaries
                    .contains_key(&r.account_id)
                    .then(|| summary(&summaries, r.account_id)),
                status: if r.status == "done" {
                    CodeRedemptionStatus::Done
                } else {
                    CodeRedemptionStatus::Pending
                },
                redeemed_at: time(r.redeemed_at),
                completed_at: r.completed_at.map(time),
                held_until: r.held_until.map(time),
            })
            .collect(),
        total: u64::try_from(total).unwrap_or(0),
    })
}

// Redeeming

fn wrong_code() -> ApiError {
    bad("bad_code", "That code isn't valid.")
}

fn already_redeemed() -> ApiError {
    conflict("already_redeemed", "You've already redeemed that code.")
}

fn locked_out(wait: std::time::Duration) -> ApiError {
    let minutes = wait.as_secs().div_ceil(60).max(1);
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "locked_out",
        format!("Too many invalid codes. Try again in {minutes} min."),
    )
    .retry_after(wait.as_secs().max(1))
}

fn unknown_client() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "unknown_client",
        "Can't redeem codes from an unrecognized request source.",
    )
}

/// The IP a redeem is locked out by: `None` when it isn't known (no address, or the shared
/// stand-in the limits use when there is none).
pub fn known_ip(ip: Option<&str>) -> Option<&str> {
    ip.map(str::trim)
        .filter(|i| !i.is_empty() && *i != "unknown")
}

/// What a code gives an account now: the cosmetics it lacks (of the batch's own and its item's,
/// badges first, each by ID), every cosmetic the code names, and the event sets it lacks (not
/// one staff took back).
struct Gives {
    all: Vec<(CosmeticKind, Uuid)>,
    new: Vec<(CosmeticKind, Uuid)>,
    events: Vec<cyex_tv_db::events::EventRow>,
}

impl Gives {
    fn nothing_new(&self, batch: &BatchRow) -> bool {
        self.new.is_empty()
            && self.events.is_empty()
            && batch.subscription_days.is_none()
            && batch.item_subscription_days.is_none()
    }
}

async fn gives(conn: &mut PgConnection, batch: &BatchRow, account: Uuid) -> ApiResult<Gives> {
    let mut all = db::batch_bundles(conn, &[batch.id])
        .await
        .map_err(db_error)?
        .remove(&batch.id)
        .unwrap_or_default();
    if let Some(item) = batch.item_id {
        for c in shop_db::item_bundles(conn, &[item])
            .await
            .map_err(db_error)?
            .remove(&item)
            .unwrap_or_default()
        {
            if !all.contains(&c) {
                all.push(c);
            }
        }
    }
    // Entitlements are always locked badges first, then paints, each by ID (as orders and
    // refunds do), so two grants can't wait on each other.
    all.sort_by_key(|(kind, id)| (*kind == CosmeticKind::Paint, *id));
    let owned = shop_db::owned_of(conn, account, &all)
        .await
        .map_err(db_error)?;
    let new = all.iter().filter(|c| !owned.contains(c)).copied().collect();
    let event_ids = cyex_tv_db::events::batch_events(conn, &[batch.id])
        .await
        .map_err(db_error)?
        .remove(&batch.id)
        .unwrap_or_default();
    let mut events = Vec::new();
    for e in cyex_tv_db::events::get_many(conn, &event_ids)
        .await
        .map_err(db_error)?
    {
        if !cyex_tv_db::events::ever_held(conn, account, e.set_id)
            .await
            .map_err(db_error)?
        {
            events.push(e);
        }
    }
    events.sort_by_key(|e| e.id);
    Ok(Gives { all, new, events })
}

/// Gives what a code gives and records the use. `via` is `redeem`, `checkout`, `trial` or
/// `trial_paid`. `days` is the subscription time given here: the batch's, the trial's as Polar
/// set it, or none when Polar gave no trial and the first period was paid instead. The days of the
/// batch's item come after them, as they would for a buyer of it (ADR 0117).
#[allow(clippy::too_many_arguments)]
async fn give(
    state: &AppState,
    tx: &mut PgConnection,
    account: Uuid,
    code: &CodeRow,
    batch: &BatchRow,
    gives: &Gives,
    days: Option<i32>,
    via: &str,
) -> ApiResult<RedeemResult> {
    let reason = format!("Code from {}", batch.name);
    let mut granted = Vec::new();
    for (kind, cosmetic) in &gives.all {
        if shop_db::grant_from(
            tx,
            *kind,
            account,
            *cosmetic,
            "code",
            &reason,
            None,
            Some(code.id),
        )
        .await
        .map_err(db_error)?
        {
            granted.push((*kind, *cosmetic));
        }
    }
    for (kind, cosmetic) in &granted {
        crate::cosmetics::announce_release(tx, &state.cdn_url, *kind, *cosmetic, true).await?;
    }
    for e in &gives.events {
        crate::event_sets::give(
            state,
            tx,
            e,
            account,
            cyex_tv_db::events::Grant {
                source: "code",
                source_ref: Some(batch.id),
                reason: Some(&reason),
                granted_by: None,
            },
        )
        .await?;
    }
    let period = match days {
        Some(days) => Some(
            subs::grant(
                tx,
                account,
                days,
                subs::Source {
                    kind: "code",
                    code_id: Some(code.id),
                    batch_id: Some(batch.id),
                },
            )
            .await
            .map_err(db_error)?,
        ),
        None => None,
    };
    let item_days = batch.item_subscription_days;
    if let Some(days) = item_days {
        let source = subs::Source {
            kind: "code",
            code_id: Some(code.id),
            batch_id: Some(batch.id),
        };
        subs::grant(tx, account, days, source)
            .await
            .map_err(db_error)?;
    }
    let timed = period.is_some() || item_days.is_some();
    // A new period gives the launched subscriber rewards the account qualifies for, at once
    // (ADR 0050).
    let rewards = if timed {
        crate::subscriber_rewards::give_now(tx, account).await?
    } else {
        0
    };
    db::record_redemption(tx, code.id, account)
        .await
        .map_err(db_error)?;
    record_audit(
        tx,
        Some(account),
        Audit::new("code.redeemed", "code_batch", &ids::to_text(batch.id)).change(
            None,
            Some(json!({
                "code_id": ids::to_text(code.id),
                "via": via,
                "granted": granted
                    .iter()
                    .map(|(k, c)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*c) }))
                    .collect::<Vec<_>>(),
                "event_ids": gives.events.iter().map(|e| ids::to_text(e.id)).collect::<Vec<_>>(),
                "subscription": period.as_ref().map(|p| json!({
                    "id": ids::to_text(p.id),
                    "starts_at": time(p.starts_at),
                    "ends_at": time(p.ends_at),
                })),
                "item_subscription_days": item_days,
                "subscriber_rewards": rewards,
            })),
        ),
    )
    .await?;
    crate::shop::notify_cosmetics(
        tx,
        account,
        "cosmetic.granted",
        &granted,
        "code",
        &format!("Redeemed a code ({})", batch.name),
        None,
    )
    .await?;
    let cosmetics = Cosmetics::load(state, tx, granted.iter()).await?;
    let (badges, paints) = cosmetics.of(&granted);
    let ends = if timed {
        // A running period counts as the Subscriber role for every role limit: read them again.
        state.limits.forget(account);
        subs::ends_at(tx, account).await.map_err(db_error)?
    } else {
        None
    };
    Ok(RedeemResult {
        name: batch.name.clone(),
        badges,
        paints,
        events: gives
            .events
            .iter()
            .map(crate::event_sets::summary)
            .collect(),
        subscription_days: timed
            .then(|| days.unwrap_or(0).saturating_add(item_days.unwrap_or(0)))
            .and_then(|d| u32::try_from(d).ok()),
        subscription_ends_at: ends.map(time),
        checkout: None,
    })
}

/// Whether redeeming a code of `batch` opens a free trial's checkout first (ADR 0055): every
/// code that gives subscription days, unless staff made the batch skip it.
pub fn starts_trial(batch: &BatchRow) -> bool {
    batch.subscription_days.is_some() && !batch.skip_checkout
}

/// Wrong redeem codes: 5 per account or 20 per IP within 15 minutes lock it out until the 15
/// minutes are over. Counted in Postgres, so a restart keeps them and every instance shares them.
const ACCOUNT_LOCKOUT_FAILURES: i32 = 5;
const IP_LOCKOUT_FAILURES: i32 = 20;
const LOCKOUT_WINDOW_SECS: i64 = 15 * 60;

/// Counts a try against each key and its limit before the code is looked up, so tries sent at
/// once can't share the last one left. Past a limit it is `locked_out` and nothing is counted.
async fn count_try(conn: &mut PgConnection, keys: &[(&str, i32)]) -> ApiResult<()> {
    for (i, (key, max)) in keys.iter().enumerate() {
        let tries = db::record_failure(conn, key, LOCKOUT_WINDOW_SECS)
            .await
            .map_err(db_error)?;
        if tries > *max {
            let wait = db::lockout_left(conn, key, *max, LOCKOUT_WINDOW_SECS)
                .await
                .map_err(db_error)?
                .unwrap_or(1);
            give_try_back(conn, &keys[..=i]).await?;
            return Err(locked_out(std::time::Duration::from_secs(
                u64::try_from(wait).unwrap_or(1),
            )));
        }
    }
    Ok(())
}

async fn give_try_back(conn: &mut PgConnection, keys: &[(&str, i32)]) -> ApiResult<()> {
    for (key, _) in keys {
        db::forget_failure(conn, key).await.map_err(db_error)?;
    }
    Ok(())
}

/// Redeems a code for the caller, from `ip`. Not one of a batch they made (`own_code`), unless they
/// are the owner: nobody gives something to themselves.
pub async fn redeem(
    state: &AppState,
    caller: &Caller,
    ip: Option<&str>,
    raw: &str,
) -> ApiResult<RedeemResult> {
    let ip = known_ip(ip).ok_or_else(unknown_client)?;
    let account_key = format!("a:{}", ids::to_text(caller.account_id));
    let ip_key = format!("ip:{ip}");
    let keys = [
        (account_key.as_str(), ACCOUNT_LOCKOUT_FAILURES),
        (ip_key.as_str(), IP_LOCKOUT_FAILURES),
    ];
    limited(state, crate::limits::AccountLimit::Redeem, caller)?;
    let mut conn = errors::conn(state).await?;
    count_try(&mut conn, &keys).await?;
    let mut known = None;
    if let Some(normalized) = normalize(raw) {
        let digest = hash(&normalized);
        if db::code_exists(&mut conn, &digest)
            .await
            .map_err(db_error)?
        {
            known = Some(digest);
        }
    }
    let Some(digest) = known else {
        return Err(wrong_code());
    };
    give_try_back(&mut conn, &keys).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(mut code) = db::find_code(&mut tx, &digest).await.map_err(db_error)? else {
        return Err(wrong_code());
    };
    let mut batch = db::get_batch(&mut tx, code.batch_id)
        .await
        .map_err(db_error)?
        .ok_or_else(wrong_code)?;
    // A trial's code is locked, and all of this checked again, once its use is held: one code many
    // people redeem at once isn't waited for twice. Any other is given here, so it is locked now.
    let trial = starts_trial(&batch);
    if !trial {
        code = db::lock_code(&mut tx, &digest)
            .await
            .map_err(db_error)?
            .ok_or_else(wrong_code)?;
        batch = db::get_batch(&mut tx, code.batch_id)
            .await
            .map_err(db_error)?
            .ok_or_else(wrong_code)?;
    }
    if batch.created_by == Some(caller.account_id) && !caller.owner {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_code",
            "You made this code, so you can't redeem it yourself.",
        ));
    }
    let now = Utc::now();
    if let Some(err) = closed(&batch, &code, now) {
        return Err(err);
    }
    // Limits over the batch are taken under its lock, so two codes can't share its last use.
    if !trial && (batch.max_uses.is_some() || batch.per_account_limit.is_some()) {
        db::lock_batch(&mut tx, batch.id).await.map_err(db_error)?;
    }
    let mine = db::lock_redemption(&mut tx, code.id, caller.account_id)
        .await
        .map_err(db_error)?;
    if mine.as_ref().is_some_and(|r| r.status == "done") {
        return Err(already_redeemed());
    }
    if db::used_by_login(&mut tx, code.id, caller.account_id)
        .await
        .map_err(db_error)?
    {
        return Err(already_redeemed());
    }
    if starts_trial(&batch) {
        crate::subscription::website_only(caller)?;
    }
    let usage = db::usage(&mut tx, code.id, batch.id, caller.account_id)
        .await
        .map_err(db_error)?;
    if let Some(err) = over_limits(&batch, usage) {
        return Err(err);
    }
    if mine.as_ref().is_some_and(|r| in_grace(r, now)) {
        return Err(held_by_checkout());
    }
    let gives = gives(&mut tx, &batch, caller.account_id).await?;
    if gives.nothing_new(&batch) {
        return Err(conflict(
            "already_owned",
            "You already own everything in this code.",
        ));
    }
    if starts_trial(&batch) {
        tx.rollback().await.map_err(sqlx_error)?;
        drop(conn);
        return start_trial(state, caller, &batch, &code).await;
    }
    let out = give(
        state,
        &mut tx,
        caller.account_id,
        &code,
        &batch,
        &gives,
        batch.subscription_days,
        "redeem",
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    if batch.subscription_days.is_some() || batch.item_subscription_days.is_some() {
        state.limits.forget(caller.account_id);
    }
    Ok(out)
}

// Free trials (ADR 0055)

fn trial_unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "trial_unavailable",
        "This code starts a free trial of the subscription, which isn't available right now. Try again later.",
    )
}

fn trial_answer(
    state: &AppState,
    batch: &BatchRow,
    days: i32,
    held: HeldCheckout,
) -> ApiResult<RedeemResult> {
    // The checkout's own provider: an earlier one may be at another than sells now.
    let merchant = Merchant::named(state, &held.provider).ok_or_else(trial_unavailable)?;
    Ok(RedeemResult {
        name: batch.name.clone(),
        badges: Vec::new(),
        paints: Vec::new(),
        events: Vec::new(),
        subscription_days: u32::try_from(days).ok(),
        subscription_ends_at: None,
        checkout: Some(CodeCheckout {
            transaction_id: held.checkout_id,
            checkout_url: Some(held.url),
            environment: merchant.environment().to_owned(),
            held_until: time(held.until),
            renews: held.after.renews,
            provider: held.provider,
            plan: crate::subscription::plan_view(held.after.plan),
            free_until: (held.after.head_days > 0)
                .then(|| time(Utc::now() + Duration::days(i64::from(held.after.head_days + days)))),
            replaces: held.after.replaces.is_some(),
        }),
    })
}

/// The days of a batch's free trial: its subscription days, at most Polar's longest trial
/// (batches from before ADR 0055 may give more).
pub fn trial_days(batch: &BatchRow) -> i32 {
    batch.subscription_days.unwrap_or(1).clamp(
        1,
        i32::try_from(crate::polar::TRIAL_DAYS_MAX).unwrap_or(1000),
    )
}

/// Whether a hold's time is up but its checkout may still turn out finished: until that is known
/// nobody can take the use, its own account included.
fn in_grace(mine: &RedemptionRow, now: DateTime<Utc>) -> bool {
    mine.status == "pending"
        && mine
            .held_until
            .is_some_and(|t| t <= now && t > now - Duration::minutes(db::HOLD_GRACE_MINUTES))
}

/// Until when a hold taken now lasts: [`HOLD_MINUTES`] from its start, never past the code's
/// deadline. A start within that time stays (`mine`, also when its checkout was closed since), so
/// trying again doesn't add any. In whole seconds, as Stripe takes it.
fn hold_until(batch: &BatchRow, mine: Option<&RedemptionRow>, now: DateTime<Utc>) -> DateTime<Utc> {
    let window = Duration::minutes(HOLD_MINUTES);
    let start = mine
        .map(|r| r.redeemed_at)
        .filter(|at| *at > now - window)
        .unwrap_or(now);
    let until = start + window;
    batch
        .expires_at
        .map_or(until, |deadline| until.min(deadline))
        .trunc_subsecs(0)
}

/// A code's checkout, and the time its use is held until.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HeldCheckout {
    after: After,
    provider: String,
    checkout_id: String,
    url: String,
    until: DateTime<Utc>,
}

/// The open checkout `row` when it is to be handed out again for `code`. One at Stripe for as long
/// as its hold runs, with the time promised then. One at Polar for as long as Polar keeps it open.
fn held_checkout(
    row: &polar_db::PolarSubscriptionRow,
    mine: Option<&RedemptionRow>,
    code: Uuid,
    now: DateTime<Utc>,
) -> Option<HeldCheckout> {
    if row.trial_code_id != Some(code) {
        return None;
    }
    let url = row.checkout_url.clone()?;
    let ends = row.checkout_expires_at?;
    let until = if row.provider == "polar" {
        (ends > now + Duration::minutes(polar_db::REUSE_MARGIN_MINUTES)).then_some(ends)?
    } else {
        let margin = Duration::minutes(HOLD_MARGIN_MINUTES);
        mine.filter(|r| r.holds(now + margin) && ends > now + margin)
            // Held for longer than the checkout is open: it was finished, and its webhook is awaited.
            .filter(|r| r.held_until.is_some_and(|t| t <= ends + margin))
            .filter(|r| {
                r.provider_transaction_id
                    .as_ref()
                    .is_none_or(|id| *id == row.checkout_id)
            })
            .and_then(|r| r.held_until)?
    };
    Some(HeldCheckout {
        after: After::of(row),
        provider: row.provider.clone(),
        checkout_id: row.checkout_id.clone(),
        url,
        until,
    })
}

/// Locks a code, its batch and the account's row for it, in that order, and checks everything
/// again: whether the code works, and room within its limits unless the account holds a use
/// already. Staff who turn the batch off wait for the lock, so they find a checkout stored under it.
async fn lock_for_trial(
    tx: &mut PgConnection,
    code: Uuid,
    account: Uuid,
) -> ApiResult<(BatchRow, Option<RedemptionRow>)> {
    let code = db::lock_code_by_id(tx, code)
        .await
        .map_err(db_error)?
        .ok_or_else(wrong_code)?;
    db::lock_batch(tx, code.batch_id).await.map_err(db_error)?;
    let batch = db::get_batch(tx, code.batch_id)
        .await
        .map_err(db_error)?
        .ok_or_else(wrong_code)?;
    let mine = db::lock_redemption(tx, code.id, account)
        .await
        .map_err(db_error)?;
    let now = Utc::now();
    if let Some(err) = closed(&batch, &code, now) {
        return Err(err);
    }
    if mine.as_ref().is_some_and(|r| r.status == "done") {
        return Err(already_redeemed());
    }
    if mine.as_ref().is_some_and(|r| r.holds(now)) {
        return Ok((batch, mine));
    }
    let usage = db::usage(tx, code.id, batch.id, account)
        .await
        .map_err(db_error)?;
    if let Some(err) = over_limits(&batch, usage) {
        return Err(err);
    }
    if mine.as_ref().is_some_and(|r| in_grace(r, now)) {
        return Err(held_by_checkout());
    }
    Ok((batch, mine))
}

/// Stores the hold of a checkout: its time and its ID.
async fn keep_hold(
    tx: &mut PgConnection,
    code: Uuid,
    account: Uuid,
    held: &HeldCheckout,
) -> ApiResult<()> {
    db::hold(tx, code, account, held.until)
        .await
        .map_err(db_error)?;
    db::set_hold_transaction(tx, code, account, &held.checkout_id)
        .await
        .map_err(db_error)
}

/// How many requests may wait for a trial code's lock at once, each with a database connection:
/// a code thousands of people redeem at the same time doesn't use up the connections of the rest.
static HOLDING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// A connection for [`take_hold`] or [`save_trial`], and the place among [`HOLDING`] it was given
/// for. Waiting for the place holds no connection.
async fn holding_conn(
    state: &AppState,
) -> ApiResult<(
    sqlx::pool::PoolConnection<sqlx::Postgres>,
    tokio::sync::SemaphorePermit<'static>,
)> {
    let place = HOLDING.acquire().await.map_err(|e| provider_error(&e))?;
    Ok((errors::conn(state).await?, place))
}

/// What a code's free trial comes after (ADR 0112): the time the account still has, and the
/// subscription it takes over, if one runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct After {
    /// Days free before the code's own, so the first payment comes after both.
    head_days: i32,
    plan: subs::Plan,
    /// Whether it goes on after the free time.
    renews: bool,
    replaces: Option<Uuid>,
}

impl After {
    fn of(row: &polar_db::PolarSubscriptionRow) -> Self {
        Self {
            head_days: row.trial_head_days.unwrap_or(0),
            plan: subs::Plan::from_db(&row.plan),
            renews: row.auto_renew.unwrap_or(false),
            replaces: row.moves_from,
        }
    }

    /// Reads it for a trial checkout at `merchant`. A running subscription keeps its plan (the one
    /// it is about to switch to, when a switch is planned) and goes on renewing if it does now.
    async fn read(
        conn: &mut PgConnection,
        merchant: &Merchant,
        account: Uuid,
        batch: &BatchRow,
    ) -> ApiResult<Self> {
        let now = Utc::now();
        let live = polar_db::live_of_account(conn, account)
            .await
            .map_err(db_error)?;
        let mut start = subs::next_start(conn, account).await.map_err(db_error)?;
        if let Some(row) = &live {
            if merchant.as_str() != "stripe" {
                return Err(conflict(
                    "already_subscribed",
                    "You already have a renewing subscription. This code starts a free trial of one, so it can't be added to it.",
                ));
            }
            if !matches!(row.status.as_str(), "active" | "trialing") {
                return Err(crate::subscription::past_due(
                    "Your last payment didn't go through. Fix it first, then redeem this code.",
                ));
            }
            let end = row.current_period_end.unwrap_or(now);
            if !row.cancel_at_period_end && end < now + Duration::hours(RENEWS_SOON_HOURS) {
                return Err(conflict(
                    "renews_soon",
                    "Your subscription renews within a few hours. Redeem this code after that.",
                ));
            }
            start = start.max(end);
        }
        Ok(Self {
            head_days: i32::try_from(crate::campaigns::head_days(start, now)).unwrap_or(i32::MAX),
            plan: live.as_ref().map_or(subs::Plan::Monthly, |r| {
                subs::Plan::from_db(r.pending_plan.as_deref().unwrap_or(&r.plan))
            }),
            renews: batch.auto_renew || live.as_ref().is_some_and(|r| !r.cancel_at_period_end),
            replaces: live.map(|r| r.id),
        })
    }
}

/// How far away the next payment of a subscription has to be for a checkout that takes it over:
/// longer than a code is held for, so it isn't charged meanwhile.
const RENEWS_SOON_HOURS: i64 = 4;

/// The use a request holds while its checkout is made.
struct Hold {
    until: DateTime<Utc>,
    /// Taken by this request; false when it was there before.
    new: bool,
    /// A Polar checkout of this code about to run out, which the new one may stand beside.
    known: Option<String>,
}

/// What [`take_hold`] found.
enum Slot {
    /// This code's checkout is open: handed out again.
    Again(HeldCheckout),
    /// The use is held for a checkout still to be made.
    Taken(Hold),
    /// Another checkout of the account can still be paid. Nothing is held.
    Occupied(Box<polar_db::PolarSubscriptionRow>),
}

/// Holds a use of the code for the account, or finds what it has open, in one transaction under
/// the code's lock.
async fn take_hold(
    conn: &mut PgConnection,
    merchant: &Merchant,
    account: Uuid,
    code: Uuid,
    days: i32,
) -> ApiResult<Slot> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (batch, mine) = lock_for_trial(&mut tx, code, account).await?;
    let open = polar_db::payable_checkout_of_account(&mut tx, account)
        .await
        .map_err(db_error)?;
    let now = Utc::now();
    if let Some(held) = open
        .as_ref()
        .and_then(|row| held_checkout(row, mine.as_ref(), code, now))
    {
        keep_hold(&mut tx, code, account, &held).await?;
        tx.commit().await.map_err(sqlx_error)?;
        return Ok(Slot::Again(held));
    }
    let running = mine.as_ref().filter(|r| r.holds(now));
    let known = open
        .as_ref()
        .filter(|row| row.provider == "polar" && row.trial_code_id == Some(code))
        .map(|row| row.checkout_id.clone());
    if known.is_none() {
        // A running hold whose checkout can't be handed out: it is about to end, or was finished
        // and waits for the webhook. Never a second checkout beside it.
        if running.is_some_and(|r| r.provider_transaction_id.is_some()) {
            return Err(held_by_checkout());
        }
        if let Some(row) = open {
            return Ok(Slot::Occupied(Box::new(row)));
        }
    }
    let polar = merchant.as_str() == "polar";
    let (until, new) = match running.and_then(|r| r.held_until) {
        // Another request of the account is making its checkout, or one was cut off: its time stays.
        Some(until) => (until, false),
        // Until Polar says how long its checkout stays open.
        None if polar => (now + Duration::minutes(HOLD_MINUTES), true),
        None => (hold_until(&batch, mine.as_ref(), now), true),
    };
    let soon = now + Duration::minutes(HOLD_MARGIN_MINUTES);
    if !polar && until <= soon {
        return Err(if batch.expires_at.is_some_and(|t| t <= soon) {
            conflict("code_expired", "That code has expired.")
        } else {
            held_by_checkout()
        });
    }
    if new {
        db::hold(&mut tx, code, account, until)
            .await
            .map_err(db_error)?;
    }
    record_audit(
        &mut tx,
        Some(account),
        Audit::new("code.trial_started", "code_batch", &ids::to_text(batch.id)).change(
            None,
            Some(json!({
                "code_id": ids::to_text(code),
                "days": days,
                "held_until": time(until),
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(Slot::Taken(Hold { until, new, known }))
}

/// Stores a checkout just made together with its hold. The account and the code are found by its ID
/// when the trial starts, so one that isn't stored is never handed out. When the code was redeemed
/// twice at once the other request's checkout stands, and is answered.
async fn save_trial(
    conn: &mut PgConnection,
    account: Uuid,
    code: Uuid,
    new: polar_db::NewCheckout<'_>,
    hold: &Hold,
) -> ApiResult<HeldCheckout> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // The code and the hold before the account, as the webhook locks them. The limits count again
    // when the hold was let go meanwhile.
    let (_, mine) = lock_for_trial(&mut tx, code, account).await?;
    let other = polar_db::insert_only_pending(&mut tx, account, new, hold.known.as_deref())
        .await
        .map_err(db_error)?;
    let held = match other {
        Some(open) => held_checkout(&open, mine.as_ref(), code, Utc::now())
            .ok_or_else(crate::subscription::checkout_open)?,
        None => HeldCheckout {
            after: After {
                head_days: new.trial_head_days.unwrap_or(0),
                plan: new.plan,
                renews: new.auto_renew.unwrap_or(false),
                replaces: new.moves_from,
            },
            provider: new.provider.to_owned(),
            checkout_id: new.checkout_id.to_owned(),
            url: new.url.unwrap_or_default().to_owned(),
            // Polar's checkout can't be given an end, so its hold lasts as long as it does. Stripe's
            // may be open a little longer than the hold, which never follows it.
            until: if new.provider == "polar" {
                new.expires_at.unwrap_or(hold.until)
            } else {
                hold.until
            },
        },
    };
    keep_hold(&mut tx, code, account, &held).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(held)
}

/// A code with subscription days: holds a use, then opens a 0$ checkout with a free trial of the
/// code's days, after the time the account still has (payment details are taken, nothing is charged).
/// Someone whose subscription runs goes through it as well, every time: the new one takes the old one
/// over once the checkout is finished (ADR 0112).
/// Nothing is given until the provider's webhook says the trial started (`trial_completed`). The
/// account's open checkout for the same code is handed out again while the use is held, until the
/// same time (ADR 0110). On the website only, as every start of a subscription.
async fn start_trial(
    state: &AppState,
    caller: &Caller,
    batch: &BatchRow,
    code: &CodeRow,
) -> ApiResult<RedeemResult> {
    crate::subscription::website_only(caller)?;
    let merchant = Merchant::selling(state).ok_or_else(trial_unavailable)?;
    limited(state, crate::limits::AccountLimit::Checkout, caller)?;
    let days = trial_days(batch);
    if !merchant.takes_free_days(u32::try_from(days).unwrap_or(1)) {
        // A batch from before the limit: shorter than promised is never given.
        return Err(conflict(
            "trial_too_long",
            "This code's free trial is longer than our payment provider allows. Contact support for another code.",
        ));
    }
    let me = caller.account_id;
    let (mut conn, place) = holding_conn(state).await?;
    let after = After::read(&mut conn, &merchant, me, batch).await?;
    let product = merchant
        .plan_product(after.plan)
        .ok_or_else(trial_unavailable)?
        .to_owned();
    let free_days = u32::try_from(after.head_days.saturating_add(days)).unwrap_or(u32::MAX);
    if !merchant.takes_free_days(free_days) {
        return Err(conflict(
            "trial_too_long",
            "This code's days and the subscription time you still have are too long together for our payment provider. Redeem it when you have less time left.",
        ));
    }
    let mut slot = take_hold(&mut conn, &merchant, me, code.id, days).await?;
    // No connection is held from here on while a provider answers.
    drop((conn, place));
    if let Slot::Occupied(row) = &slot {
        // One payable subscription checkout per account (as `startSubscriptionCheckout`): another
        // one makes room or has to be finished first.
        crate::subscription::make_room(state, row).await?;
        let (mut conn, _place) = holding_conn(state).await?;
        slot = take_hold(&mut conn, &merchant, me, code.id, days).await?;
    }
    let hold = match slot {
        Slot::Again(held) => return trial_answer(state, batch, days, held),
        Slot::Occupied(_) => return Err(crate::subscription::checkout_open()),
        Slot::Taken(hold) => hold,
    };
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/redeem?trial={{CHECKOUT_ID}}");
    let made = merchant
        .trial_checkout(
            &product,
            &ids::to_text(me),
            &origin,
            &success,
            free_days,
            "code",
            Some(hold.until),
        )
        .await;
    let (mut conn, _place) = holding_conn(state).await?;
    let saved = match made {
        // A checkout made without a trial would charge the full price at once: never
        // handed out.
        Ok(checkout) if checkout.trial && checkout.url.is_some() => {
            let new = polar_db::NewCheckout {
                provider: merchant.as_str(),
                checkout_id: &checkout.id,
                currency: checkout.currency.as_deref(),
                url: checkout.url.as_deref(),
                expires_at: checkout.expires_at,
                plan: after.plan,
                product_id: &product,
                trial_code_id: Some(code.id),
                campaign_id: None,
                // Promised now: a later change to the batch doesn't change this trial.
                auto_renew: Some(after.renews),
                trial_head_days: Some(after.head_days),
                moves_from: after.replaces,
            };
            save_trial(&mut conn, me, code.id, new, &hold).await
        }
        Ok(checkout) if checkout.url.is_some() => Err(conflict(
            "trial_used",
            "This account can't start a free trial (it may have had one before). Subscribe on the subscription page instead.",
        )),
        Ok(_) => Err(provider_error(&"no usable checkout link")),
        Err(err) => Err(provider_error(&err)),
    };
    match saved {
        Ok(held) => trial_answer(state, batch, days, held),
        Err(err) => {
            // Only the hold taken here, and only while no other request stored a checkout on it.
            if hold.new {
                db::cancel_hold(&mut conn, code.id, me)
                    .await
                    .map_err(db_error)?;
            }
            Err(err)
        }
    }
}

/// The provider says the subscription of a code's trial checkout began: gives what the code gives
/// and counts the use, once. `days` is the trial's length as it set it; `None` when it gave
/// no trial and the first period was paid instead (the paid time is added by the order, the
/// code gives the rest). A checkout whose hold ran out is still honoured: the person onboarded.
/// Of a code deleted since, the trial's days are left: its other rewards went with it. False when
/// the use was counted before, or nothing was given.
pub async fn trial_completed(
    state: &AppState,
    tx: &mut PgConnection,
    account: Uuid,
    code_id: Uuid,
    days: Option<i32>,
) -> ApiResult<bool> {
    // The code before the use, as redeeming locks them.
    let Some(code) = db::lock_code_by_id(tx, code_id).await.map_err(db_error)? else {
        let Some(days) = days else {
            return Ok(false);
        };
        let source = subs::Source {
            kind: "code",
            code_id: None,
            batch_id: None,
        };
        subs::grant(tx, account, days, source)
            .await
            .map_err(db_error)?;
        crate::subscriber_rewards::give_now(tx, account).await?;
        return Ok(true);
    };
    let mine = db::lock_redemption(tx, code_id, account)
        .await
        .map_err(db_error)?;
    if mine.as_ref().is_some_and(|r| r.status == "done") {
        return Ok(false);
    }
    let Some(batch) = db::get_batch(tx, code.batch_id).await.map_err(db_error)? else {
        return Ok(false);
    };
    let gives = gives(tx, &batch, account).await?;
    let via = if days.is_some() {
        "trial"
    } else {
        "trial_paid"
    };
    give(state, tx, account, &code, &batch, &gives, days, via).await?;
    Ok(true)
}

/// A trial checkout that expired or was closed at its provider: its hold ends. Nothing when the hold
/// has moved on to another.
pub async fn trial_expired(tx: &mut PgConnection, checkout_id: &str) -> ApiResult<()> {
    db::cancel_hold_of(tx, checkout_id)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> CodeBatchInput {
        CodeBatchInput {
            name: "Launch".into(),
            prefix: "gift".into(),
            count: 10,
            uses_per_code: None,
            expires_at: None,
            item_id: None,
            badge_ids: vec![ids::to_text(ids::new_id())],
            paint_ids: vec![],
            event_ids: vec![],
            code: None,
            length: None,
            max_uses: None,
            per_account_limit: None,
            starts_at: None,
            note: None,
            subscription_days: None,
            skip_checkout: None,
            auto_renew: None,
        }
    }

    fn row() -> BatchRow {
        BatchRow {
            id: ids::new_id(),
            name: "B".into(),
            prefix: "".into(),
            item_id: None,
            code_count: 2,
            uses_per_code: 3,
            expires_at: None,
            disabled_at: None,
            disabled_by: None,
            created_by: None,
            created_at: Utc::now(),
            custom: false,
            code_length: 12,
            max_uses: None,
            per_account_limit: None,
            starts_at: None,
            note: String::new(),
            subscription_days: None,
            item_subscription_days: None,
            skip_checkout: false,
            auto_renew: true,
            redemptions: 0,
            pending: 0,
            disabled_codes: 0,
        }
    }

    #[test]
    fn generated_codes_are_one_string_of_6_to_12_characters() {
        for len in LENGTH_MIN..=LENGTH_MAX {
            let len = len as usize;
            let code = generate("", len);
            assert_eq!(code.len(), len, "{code}");
            assert!(code.bytes().all(|b| ALPHABET.contains(&b)), "{code}");
            assert!(!code.contains(['0', '1', 'I', 'L', 'O', '-', ' ']));
            // Read back the same however it is typed.
            let n = normalize(&code).unwrap();
            assert_eq!(n, code);
            let typed: String = code
                .to_lowercase()
                .chars()
                .enumerate()
                .flat_map(|(i, c)| {
                    if i % 3 == 2 {
                        vec![c, '-']
                    } else {
                        vec![c, ' ']
                    }
                })
                .collect();
            assert_eq!(normalize(&typed).unwrap(), n, "{typed}");
        }
        // A prefix counts in the length; the rest is random.
        let gift = generate("GIFT", 10);
        assert_eq!(gift.len(), 10);
        assert!(gift.starts_with("GIFT"));
        assert!(gift[4..].bytes().all(|b| ALPHABET.contains(&b)));
        assert_ne!(generate("X", 12), generate("X", 12));
        // Every character turns up: the sampling isn't stuck on part of the alphabet.
        let mut seen = HashSet::new();
        for _ in 0..400 {
            seen.extend(generate("", 12).bytes());
        }
        assert_eq!(seen.len(), ALPHABET.len());
    }

    #[test]
    fn old_codes_still_normalize() {
        assert_eq!(
            normalize("GOLD-0000-1111-2222-3333"),
            normalize("G0LD-OOOO-IIII-2222-3333")
        );
        assert_eq!(
            normalize("gift-abcd-efgh-jkmn-pqrs").as_deref(),
            Some("G1FTABCDEFGHJKMNPQRS")
        );
        // The longest old code: a 12-character prefix and 32 random characters.
        let old = format!("{}-{}", "P".repeat(12), ["ABCD"; 8].join("-"));
        assert_eq!(normalize(&old).map(|n| n.len()), Some(44));
        // An old 4-character custom code.
        assert!(normalize("A-B-C-D").is_some());
        assert_eq!(normalize("GIFT-ABCD-EFGH-JKMN-PQR$"), None);
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("ABC"), None);
        assert_eq!(normalize(&"A".repeat(45)), None);
    }

    #[test]
    fn days_start_a_trial_unless_staff_skip_the_checkout() {
        let now = Utc::now();
        let days = |n: u32, skip: Option<bool>| CodeBatchInput {
            subscription_days: Some(n),
            skip_checkout: skip,
            ..input()
        };
        let trial = batch_input(&days(730, None), now).unwrap();
        assert!(!trial.skip_checkout);
        // A trial is as long as a checkout takes; days given at once go up to ten years.
        assert_eq!(
            batch_input(&days(731, None), now).unwrap_err().code,
            "bad_days"
        );
        let direct = batch_input(&days(3650, Some(true)), now).unwrap();
        assert!(direct.skip_checkout);
        // Skipping is only for days, and not beside a checkout of the batch's own.
        let none = CodeBatchInput {
            skip_checkout: Some(true),
            ..input()
        };
        assert_eq!(
            batch_input(&none, now).unwrap_err().code,
            "bad_skip_checkout"
        );
        let mut batch = row();
        assert!(!starts_trial(&batch));
        batch.subscription_days = Some(2000);
        assert!(starts_trial(&batch));
        assert_eq!(trial_days(&batch), 1000);
        batch.skip_checkout = true;
        assert!(!starts_trial(&batch));
    }

    #[test]
    fn renewal_can_be_turned_off_only_for_trial_codes() {
        let now = Utc::now();
        // Left out: renews, as every code did before.
        let trial = CodeBatchInput {
            subscription_days: Some(30),
            ..input()
        };
        assert!(batch_input(&trial, now).unwrap().auto_renew);
        let off = CodeBatchInput {
            auto_renew: Some(false),
            ..trial.clone()
        };
        assert!(!batch_input(&off, now).unwrap().auto_renew);
        // Not for codes without days, nor for days given at once.
        let no_days = CodeBatchInput {
            auto_renew: Some(false),
            ..input()
        };
        assert_eq!(
            batch_input(&no_days, now).unwrap_err().code,
            "bad_auto_renew"
        );
        let direct = CodeBatchInput {
            skip_checkout: Some(true),
            ..off
        };
        assert_eq!(
            batch_input(&direct, now).unwrap_err().code,
            "bad_auto_renew"
        );
    }

    #[test]
    fn hashes_differ_per_code() {
        let a = hash("GIFTABCDEFGHJKMNPQRS");
        assert_eq!(a, hash("GIFTABCDEFGHJKMNPQRS"));
        assert_ne!(a, hash("GIFTABCDEFGHJKMNPQRT"));
    }

    #[test]
    fn hints_leave_six_random_characters_hidden() {
        // Old codes (no prefix known) keep their last four.
        assert_eq!(hint("GIFT-ABCD-EFGH-JKMN", ""), "…JKMN");
        // 10 random characters: 4 shown, 6 hidden.
        assert_eq!(hint("K7PX2QMWRT", ""), "…MWRT");
        // A prefix and 8 random: only 2 shown.
        assert_eq!(hint("GIFTK7PX2QMW", "GIFT"), "…MW");
        // 6 or 7 random characters: nothing or one.
        assert_eq!(hint("GIFTK7PX2Q", "GIFT"), "GIFT…");
        assert_eq!(hint("K7PX2Q", ""), "…");
        assert_eq!(hint("K7PX2QM", ""), "…M");
        assert_eq!(hint("AB", ""), "…");
    }

    #[test]
    fn redeeming_needs_a_known_ip() {
        assert_eq!(known_ip(Some("203.0.113.9")), Some("203.0.113.9"));
        assert_eq!(known_ip(Some("unknown")), None);
        assert_eq!(known_ip(Some(" ")), None);
        assert_eq!(known_ip(None), None);
    }

    #[test]
    fn prefixes_and_names() {
        assert_eq!(prefix(" gift ").unwrap(), "GIFT");
        assert_eq!(prefix("").unwrap(), "");
        assert_eq!(prefix("ABCDEF").unwrap(), "ABCDEF");
        for bad in ["GIFT-1", "ABCDEFG", "ÄB"] {
            assert_eq!(prefix(bad).unwrap_err().code, "bad_prefix", "{bad}");
        }
        assert!(batch_name("Launch giveaway").is_ok());
        assert_eq!(batch_name("").unwrap_err().code, "bad_name");
    }

    #[test]
    fn custom_codes() {
        let (shown, n) = custom_code(" stream2026 ").unwrap();
        assert_eq!(shown, "STREAM2026");
        assert_eq!(n, "STREAM2026");
        assert_eq!(
            custom_code("cool42").unwrap(),
            ("COOL42".into(), "C00142".into())
        );
        assert!(custom_code(&"Z".repeat(12)).is_ok());
        for bad in [
            "abcde",
            "has space",
            "stream-2026",
            "x".repeat(13).as_str(),
            "emoji😀x",
            "A_B_C_D",
        ] {
            assert_eq!(
                custom_code(bad).unwrap_err().code,
                "bad_custom_code",
                "{bad}"
            );
        }
    }

    #[test]
    fn batch_input_is_checked() {
        let now = Utc::now();
        let ok = batch_input(&input(), now).unwrap();
        assert_eq!(
            (ok.prefix.as_str(), ok.length, ok.uses_per_code),
            ("GIFT", 12, 1)
        );
        assert!(ok.custom.is_none());
        // Without a length: 10, or the prefix and 8 random characters, up to 12.
        let mut i = input();
        i.prefix = "SWEEP".into();
        assert_eq!(batch_input(&i, now).unwrap().length, 12);
        i.prefix = "GO".into();
        assert_eq!(batch_input(&i, now).unwrap().length, 10);
        i.prefix = String::new();
        assert_eq!(batch_input(&i, now).unwrap().length, 10);
        i.prefix = "ABCDEF".into();
        assert_eq!(batch_input(&i, now).unwrap().length, 12);

        let mut i = input();
        i.code = Some("mycode".into());
        assert_eq!(batch_input(&i, now).unwrap_err().code, "bad_custom_code");
        i.count = 1;
        let c = batch_input(&i, now).unwrap();
        assert_eq!(c.custom, Some(("MYCODE".into(), "MYC0DE".into())));
        assert_eq!(c.prefix, "");
        i.code = Some("my-code".into());
        assert_eq!(batch_input(&i, now).unwrap_err().code, "bad_custom_code");

        type Change = Box<dyn Fn(&mut CodeBatchInput)>;
        let bad_cases: Vec<(&str, Change)> = vec![
            ("bad_length", Box::new(|i| i.length = Some(5))),
            ("bad_length", Box::new(|i| i.length = Some(13))),
            // "GIFT" in 9 characters leaves 5 random ones.
            ("bad_prefix", Box::new(|i| i.length = Some(9))),
            ("bad_prefix", Box::new(|i| i.prefix = "ABCDEFG".into())),
            (
                "bad_prefix",
                Box::new(|i| {
                    i.prefix = "ABCDE".into();
                    i.length = Some(10);
                }),
            ),
            ("bad_uses", Box::new(|i| i.uses_per_code = Some(0))),
            ("bad_uses", Box::new(|i| i.uses_per_code = Some(1_000_001))),
            ("bad_max_uses", Box::new(|i| i.max_uses = Some(0))),
            (
                "bad_account_limit",
                Box::new(|i| i.per_account_limit = Some(1001)),
            ),
            ("bad_days", Box::new(|i| i.subscription_days = Some(3651))),
            ("bad_note", Box::new(|i| i.note = Some("n".repeat(501)))),
            (
                "bad_window",
                Box::new(|i| i.starts_at = Some("2020-01-01T00:00:00Z".into())),
            ),
            ("bad_count", Box::new(|i| i.count = 1001)),
        ];
        for (code, change) in bad_cases {
            let mut i = input();
            change(&mut i);
            assert_eq!(batch_input(&i, now).unwrap_err().code, code);
        }
        let mut i = input();
        i.starts_at = Some((now + Duration::days(2)).to_rfc3339());
        i.expires_at = Some((now + Duration::days(1)).to_rfc3339());
        assert_eq!(batch_input(&i, now).unwrap_err().code, "bad_window");

        // Days of subscription alone are something to give.
        let mut i = input();
        i.badge_ids.clear();
        assert_eq!(batch_input(&i, now).unwrap_err().code, "bad_cosmetics");
        i.subscription_days = Some(30);
        let c = batch_input(&i, now).unwrap();
        assert_eq!(c.subscription_days, Some(30));
    }

    #[test]
    fn statuses() {
        let now = Utc::now();
        let mut b = row();
        assert_eq!(status(&b, now), CodeBatchStatus::Active);
        b.starts_at = Some(now + Duration::hours(1));
        assert_eq!(status(&b, now), CodeBatchStatus::Scheduled);
        b.starts_at = None;
        b.redemptions = 6;
        assert_eq!(status(&b, now), CodeBatchStatus::UsedUp);
        b.redemptions = 2;
        b.max_uses = Some(2);
        assert_eq!(status(&b, now), CodeBatchStatus::UsedUp);
        b.expires_at = Some(now - Duration::seconds(1));
        assert_eq!(status(&b, now), CodeBatchStatus::Expired);
        b.disabled_at = Some(now);
        assert_eq!(status(&b, now), CodeBatchStatus::Disabled);
    }

    #[test]
    fn limits() {
        let mut b = row();
        // Finished uses, and others' holds on top of them.
        let u = |done: (i64, i64), held: i64, account| db::Usage {
            code: done.0 + held,
            batch: done.1 + held,
            account,
            code_done: done.0,
            batch_done: done.1,
        };
        let refused = |b: &BatchRow, u| over_limits(b, u).map(|e| e.code);
        assert_eq!(refused(&b, u((2, 2), 0, 0)), None);
        assert_eq!(refused(&b, u((3, 3), 0, 0)), Some("code_used_up"));
        // Each hold takes one use, and says so when only holds are in the way.
        assert_eq!(refused(&b, u((0, 0), 2, 0)), None);
        assert_eq!(refused(&b, u((1, 1), 2, 0)), Some("code_held"));
        assert_eq!(refused(&b, u((3, 3), 1, 0)), Some("code_used_up"));
        b.max_uses = Some(4);
        assert_eq!(refused(&b, u((0, 4), 0, 0)), Some("code_used_up"));
        assert_eq!(refused(&b, u((0, 3), 1, 0)), Some("code_held"));
        b.per_account_limit = Some(1);
        assert_eq!(refused(&b, u((0, 0), 0, 1)), Some("code_limit_reached"));
        assert_eq!(refused(&b, u((0, 3), 1, 1)), Some("code_limit_reached"));
    }

    fn redemption(
        status: &str,
        redeemed_at: DateTime<Utc>,
        held_until: Option<DateTime<Utc>>,
        checkout: Option<&str>,
    ) -> RedemptionRow {
        RedemptionRow {
            code_id: ids::new_id(),
            account_id: ids::new_id(),
            status: status.into(),
            held_until,
            provider_transaction_id: checkout.map(str::to_owned),
            redeemed_at,
            completed_at: None,
        }
    }

    #[test]
    fn a_hold_lasts_two_hours_from_its_start_and_never_past_the_deadline() {
        let now = Utc::now().trunc_subsecs(0);
        let mut b = row();
        assert_eq!(hold_until(&b, None, now), now + Duration::hours(2));
        // Trying again keeps the start, also after the first checkout was closed.
        let start = now - Duration::minutes(90);
        for status in ["pending", "canceled"] {
            let mine = redemption(status, start, None, None);
            assert_eq!(
                hold_until(&b, Some(&mine), now),
                now + Duration::minutes(30)
            );
        }
        // After the two hours a new hold starts.
        let old = redemption("canceled", now - Duration::hours(2), None, None);
        assert_eq!(hold_until(&b, Some(&old), now), now + Duration::hours(2));
        b.expires_at = Some(now + Duration::minutes(10));
        assert_eq!(hold_until(&b, None, now), now + Duration::minutes(10));
        b.expires_at = Some(now + Duration::days(1));
        assert_eq!(hold_until(&b, None, now), now + Duration::hours(2));
    }

    #[test]
    fn a_hold_that_just_ended_still_waits_for_its_checkout() {
        let now = Utc::now();
        let ended = |status: &str, minutes: i64| {
            let until = now - Duration::minutes(minutes);
            in_grace(&redemption(status, now, Some(until), Some("cs_1")), now)
        };
        assert!(ended("pending", 0));
        assert!(ended("pending", db::HOLD_GRACE_MINUTES - 1));
        assert!(!ended("pending", db::HOLD_GRACE_MINUTES));
        assert!(!ended("pending", -5));
        assert!(!ended("canceled", 1));
    }

    #[test]
    fn a_held_checkout_is_handed_out_again_until_the_same_time() {
        let now = Utc::now();
        let code = ids::new_id();
        let checkout = |provider: &str, minutes: i64| polar_db::PolarSubscriptionRow {
            id: ids::new_id(),
            account_id: ids::new_id(),
            checkout_id: "cs_1".into(),
            polar_subscription_id: None,
            polar_customer_id: None,
            status: "pending".into(),
            current_period_end: None,
            cancel_at_period_end: false,
            created_at: now,
            updated_at: now,
            currency: None,
            checkout_url: Some("https://checkout.stripe.com/c/pay/cs_1".into()),
            checkout_expires_at: Some(now + Duration::minutes(minutes)),
            polar_modified_at: None,
            plan: "monthly".into(),
            product_id: None,
            trial_code_id: Some(code),
            pending_plan: None,
            pending_applies_at: None,
            campaign_id: None,
            auto_renew: Some(true),
            trial_head_days: None,
            provider: provider.into(),
            moves_from: None,
            charge_moved_from: None,
            charge_moved_to: None,
            charge_move_from: None,
            charge_move_to: None,
            charge_switch_to: None,
        };
        let hold = |minutes: i64, id: &str| {
            let until = now + Duration::minutes(minutes);
            redemption("pending", now, Some(until), Some(id))
        };
        let until = |row: &polar_db::PolarSubscriptionRow, mine: Option<&RedemptionRow>, code| {
            held_checkout(row, mine, code, now).map(|h| (h.until - now).num_minutes())
        };
        // The hold's time, not the checkout's, which may be open for longer.
        let stripe = checkout("stripe", 31);
        let mine = hold(5, "cs_1");
        assert_eq!(until(&stripe, Some(&mine), code), Some(5));
        assert_eq!(until(&stripe, Some(&mine), ids::new_id()), None);
        assert_eq!(until(&stripe, Some(&hold(1, "cs_1")), code), None);
        assert_eq!(until(&stripe, Some(&hold(5, "cs_2")), code), None);
        // Finished, and held on until the webhook is in.
        assert_eq!(until(&stripe, Some(&hold(24 * 60, "cs_1")), code), None);
        assert_eq!(until(&stripe, None, code), None);
        // One made before holds were two hours keeps the time it was promised.
        let old = checkout("stripe", 20 * 60);
        assert_eq!(until(&old, Some(&hold(20 * 60, "cs_1")), code), Some(1200));
        // Polar's own time decides, with its margin.
        assert_eq!(until(&checkout("polar", 50), None, code), Some(50));
        assert_eq!(until(&checkout("polar", 10), None, code), None);
    }

    #[test]
    fn closed_codes() {
        let now = Utc::now();
        let mut b = row();
        let mut c = CodeRow {
            id: ids::new_id(),
            batch_id: b.id,
            code_hash: vec![],
            uses: 0,
            hint: String::new(),
            disabled_at: None,
        };
        assert!(closed(&b, &c, now).is_none());
        c.disabled_at = Some(now);
        assert_eq!(closed(&b, &c, now).unwrap().code, "code_disabled");
        c.disabled_at = None;
        b.starts_at = Some(now + Duration::minutes(5));
        assert_eq!(closed(&b, &c, now).unwrap().code, "code_not_started");
        b.starts_at = None;
        b.expires_at = Some(now);
        assert_eq!(closed(&b, &c, now).unwrap().code, "code_expired");
    }
}
