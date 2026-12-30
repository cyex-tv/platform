//! Campaigns (ADR 0056, 0081): staff reward accounts that did something (for now: imported
//! emotes) with free subscription days, as a thank-you.
//!
//! - Staff (`campaigns.manage`, or its finer `campaigns.view`, `.edit` and `.delete`) make, change,
//!   switch on and off and remove campaigns.
//! - Since ADR 0081 the days are given at once, with no checkout and no card: as soon as a
//!   running campaign opens for an account ([`give_open`], after an imported emote or a rule
//!   that fired), or when the account claims an offer it can still take (`claimCampaignOffer`,
//!   for imports made before the campaign started). One gift per account and campaign; earlier
//!   subscriptions, trials and other campaigns don't count against it.
//! - Polar trial checkouts made before ADR 0081 are still honoured by the webhook
//!   ([`trial_started`], [`paid_instead`]); a claim given meanwhile makes the webhook revoke
//!   that subscription, so nobody gets the days twice.

use axum::http::StatusCode;
use chrono::{DateTime, Duration, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::campaigns::{self as db, CampaignFields, CampaignRow, Deleted};
use cyex_tv_db::ids;
use cyex_tv_db::polar_subscriptions as polar_db;
use cyex_tv_db::subscriptions as subs;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    Campaign, CampaignClaim, CampaignInput, CampaignOffer, CampaignOfferState, CampaignRepeat,
    CampaignReward, CampaignTrigger, SubscriptionCheckout,
};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::merchant::Merchant;
use crate::shop::{limited, provider_error, staff_rate_limited};
use crate::state::AppState;
use crate::views::time;

/// The most days a campaign gives (Polar's longest trial, which trials made there still have).
pub const TRIAL_DAYS_MAX: u32 = crate::polar::TRIAL_DAYS_MAX;
/// The most days of a new trial: the shortest limit of the providers a checkout can go to.
pub const CHECKOUT_TRIAL_DAYS_MAX: u32 = crate::stripe::TRIAL_DAYS_MAX;
const NAME_MAX: usize = 80;
const BODY_MAX: usize = 300;
const NOTE_MAX: usize = 200;

// Checks (pure)

fn line(raw: &str, max: usize, code: &'static str, what: &str) -> ApiResult<String> {
    let t = raw.trim();
    if t.is_empty() || t.chars().count() > max || text::has_unsafe(t, false) {
        return Err(bad(code, format!("{what} takes 1 to {max} characters.")));
    }
    Ok(t.to_owned())
}

fn optional(
    raw: Option<&str>,
    max: usize,
    code: &'static str,
    what: &str,
) -> ApiResult<Option<String>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(t) => line(t, max, code, what).map(Some),
    }
}

fn instant(raw: Option<&str>) -> ApiResult<Option<DateTime<Utc>>> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            DateTime::parse_from_rfc3339(s)
                .map(|t| t.with_timezone(&Utc))
                .map_err(|_| bad("bad_time", "Times are RFC 3339, like 2027-02-01T00:00:00Z."))
        })
        .transpose()
}

/// A campaign's fields, checked: (name, title, body, trial days, start, end, note).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub title: String,
    pub body: Option<String>,
    pub trigger: CampaignTrigger,
    pub reward: CampaignReward,
    pub trial_days: i32,
    pub auto_renew: bool,
    pub enabled: bool,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub repeat: CampaignRepeat,
}

/// Checks a campaign input. `now` is the start when none is given.
pub fn checked(input: &CampaignInput, now: DateTime<Utc>) -> ApiResult<Checked> {
    let name = line(&input.name, NAME_MAX, "bad_name", "The name")?;
    let title = line(&input.title, NAME_MAX, "bad_title", "The headline")?;
    let body = optional(input.body.as_deref(), BODY_MAX, "bad_body", "The text")?;
    let note = optional(input.note.as_deref(), NOTE_MAX, "bad_note", "The note")?;
    // Moving to another provider takes its checkout, and the subscription carries on after it.
    let moves = input.trigger == CampaignTrigger::ProviderMove;
    let reward = if moves {
        CampaignReward::SubscriptionTrial
    } else {
        input.reward.unwrap_or(CampaignReward::SubscriptionDays)
    };
    if input.trial_days == 0 || input.trial_days > TRIAL_DAYS_MAX {
        return Err(bad("bad_days", "A campaign gives 1 to 1.000 days."));
    }
    let starts_at = instant(input.starts_at.as_deref())?.unwrap_or(now);
    let ends_at = instant(input.ends_at.as_deref())?;
    if ends_at.is_some_and(|e| e <= starts_at) {
        return Err(bad("bad_end_time", "Choose an end time after the start."));
    }
    let repeat = input.repeat.unwrap_or_default();
    // Only rules fire with a key (the platform linked, ADR 0086); an import happens once.
    if repeat == CampaignRepeat::PerTrigger && input.trigger != CampaignTrigger::Rules {
        return Err(bad(
            "bad_repeat",
            "Only a campaign opened by trigger rules can be claimed once per platform linked.",
        ));
    }
    Ok(Checked {
        name,
        title,
        body,
        trigger: input.trigger,
        reward,
        trial_days: i32::try_from(input.trial_days).unwrap_or(1),
        // Days never renew: only a Polar trial keeps the switch.
        auto_renew: moves
            || (reward == CampaignReward::SubscriptionTrial && input.auto_renew.unwrap_or(false)),
        enabled: input.enabled.unwrap_or(false),
        starts_at,
        ends_at,
        note,
        repeat,
    })
}

/// A trial can't be longer than a checkout takes ([`CHECKOUT_TRIAL_DAYS_MAX`]). One made before that
/// limit can still be changed, or turned off, with the days it has (`before`).
pub fn check_trial_length(c: &Checked, before: Option<&CampaignRow>) -> ApiResult<()> {
    let trial = CampaignReward::SubscriptionTrial;
    let kept =
        before.is_some_and(|b| b.trial_days == c.trial_days && reward_of(&b.reward) == trial);
    let max = i32::try_from(CHECKOUT_TRIAL_DAYS_MAX).unwrap_or(730);
    if c.reward == trial && c.trial_days > max && !kept {
        return Err(bad("bad_days", "A free trial takes 1 to 730 days."));
    }
    Ok(())
}

/// Refuses free time longer than `merchant` starts a subscription with (`trial_too_long`).
pub(crate) fn check_free_time(merchant: &Merchant, days: u32) -> ApiResult<()> {
    if !merchant.takes_free_days(days) {
        return Err(conflict(
            "trial_too_long",
            "The free time and the subscription time you still have are too long together for our payment provider. Claim it when you have less time left.",
        ));
    }
    Ok(())
}

/// Where an account stands with a campaign it did the trigger of: claimed first, then a Polar
/// trial checkout it started, else free to take. Nobody who did the trigger is turned away
/// (ADR 0081: earlier subscriptions and trials don't count against an offer).
pub fn offer_state(claimed: bool, started: bool) -> CampaignOfferState {
    if claimed {
        CampaignOfferState::Claimed
    } else if started {
        CampaignOfferState::Pending
    } else {
        CampaignOfferState::Eligible
    }
}

/// Whole days from `now` to `start`, where a trial put after the account's running time would
/// begin (ADR 0085), rounded up so the first charge never comes before that time ends. 0 when
/// nothing runs.
pub fn head_days(start: DateTime<Utc>, now: DateTime<Utc>) -> u32 {
    let seconds = (start - now).num_seconds();
    if seconds <= 0 {
        return 0;
    }
    u32::try_from((seconds + 86_399) / 86_400).unwrap_or(u32::MAX)
}

/// The days a campaign trial gives when Polar says it started (ADR 0085): Polar's length less
/// the running time it was put after (`head`), else the campaign's own days, 1 to
/// [`TRIAL_DAYS_MAX`]. Rows made before the head was stored have none: Polar's length is the
/// campaign's.
pub fn trial_days_given(polar: Option<i32>, head: Option<i32>, campaign: Option<i32>) -> i32 {
    let max = i32::try_from(TRIAL_DAYS_MAX).unwrap_or(1000);
    let days = match polar {
        Some(polar) => polar.saturating_sub(head.unwrap_or(0).max(0)),
        None => campaign.unwrap_or(1),
    };
    days.clamp(1, max)
}

fn trigger_of(raw: &str) -> CampaignTrigger {
    CampaignTrigger::parse(raw).unwrap_or(CampaignTrigger::EmoteImport)
}

fn reward_of(raw: &str) -> CampaignReward {
    CampaignReward::parse(raw).unwrap_or(CampaignReward::SubscriptionDays)
}

/// The account didn't do what the campaign rewards.
fn not_triggered(row: &CampaignRow) -> ApiError {
    conflict(
        "campaign_not_eligible",
        if trigger_of(&row.trigger) == CampaignTrigger::EmoteImport {
            "This offer is for people who imported their emotes. Import yours first."
        } else {
            "This offer isn't open to your account."
        },
    )
}

fn count(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

fn view(row: &CampaignRow, triggered: i64, started: i64, claimed: i64) -> Campaign {
    Campaign {
        id: ids::to_text(row.id),
        name: row.name.clone(),
        title: row.title.clone(),
        body: row.body.clone(),
        trigger: trigger_of(&row.trigger),
        reward: reward_of(&row.reward),
        trial_days: u32::try_from(row.trial_days).unwrap_or(1),
        auto_renew: row.auto_renew,
        repeat: CampaignRepeat::parse(&row.repeat).unwrap_or_default(),
        enabled: row.enabled,
        starts_at: time(row.starts_at),
        ends_at: row.ends_at.map(time),
        note: row.note.clone(),
        active: row.active_at(Utc::now()),
        triggered: count(triggered),
        started: count(started),
        claimed: count(claimed),
        created_at: time(row.created_at),
        updated_at: time(row.updated_at),
    }
}

fn audit_of(row: &CampaignRow) -> serde_json::Value {
    json!({
        "name": row.name,
        "title": row.title,
        "body": row.body,
        "trigger": row.trigger,
        "trial_days": row.trial_days,
        "auto_renew": row.auto_renew,
        "repeat": row.repeat,
        "enabled": row.enabled,
        "starts_at": time(row.starts_at),
        "ends_at": row.ends_at.map(time),
        "note": row.note,
    })
}

// Staff

async fn views(conn: &mut PgConnection, rows: &[CampaignRow]) -> ApiResult<Vec<Campaign>> {
    let triggered = db::triggered_counts(conn).await.map_err(db_error)?;
    let claims = db::claim_counts(conn).await.map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|r| {
            let (s, c) = claims.get(&r.id).copied().unwrap_or_default();
            view(r, triggered.get(&r.id).copied().unwrap_or(0), s, c)
        })
        .collect())
}

/// Who sees campaigns and their rules: the finer write permissions pass too.
pub(crate) const SEE: &[&str] = &[
    permissions::CAMPAIGNS_MANAGE,
    permissions::CAMPAIGNS_VIEW,
    permissions::CAMPAIGNS_EDIT,
    permissions::CAMPAIGNS_DELETE,
];
pub(crate) const EDIT: &[&str] = &[permissions::CAMPAIGNS_MANAGE, permissions::CAMPAIGNS_EDIT];
pub(crate) const DELETE: &[&str] = &[permissions::CAMPAIGNS_MANAGE, permissions::CAMPAIGNS_DELETE];

/// Every campaign with its counts, newest first. Needs `campaigns.manage`.
pub async fn list(state: &AppState, caller: &Caller) -> ApiResult<Vec<Campaign>> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, SEE).await?;
    let rows = db::list(&mut conn).await.map_err(db_error)?;
    views(&mut conn, &rows).await
}

async fn one(conn: &mut PgConnection, row: CampaignRow) -> ApiResult<Campaign> {
    views(conn, &[row])
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

fn fields(c: &Checked) -> CampaignFields<'_> {
    CampaignFields {
        name: &c.name,
        title: &c.title,
        body: c.body.as_deref(),
        trigger: c.trigger.as_str(),
        reward: c.reward.as_str(),
        trial_days: c.trial_days,
        auto_renew: c.auto_renew,
        enabled: c.enabled,
        starts_at: c.starts_at,
        ends_at: c.ends_at,
        note: c.note.as_deref(),
        repeat: c.repeat.as_str(),
    }
}

/// A campaign that gives subscription days gives them with no payment, so it needs the
/// permission staff need to give days themselves (`subscriptions.grant`), as codes do. So does the
/// one for moving: its days come on top of the time that is moved.
async fn may_give_days(conn: &mut PgConnection, caller: &Caller, c: &Checked) -> ApiResult<()> {
    if c.reward == CampaignReward::SubscriptionDays || c.trigger == CampaignTrigger::ProviderMove {
        require_any(conn, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    }
    Ok(())
}

/// A rule opens campaigns to whoever meets it, so one that opens a campaign giving days needs the
/// same permission: `campaign`, or any with this `trigger`.
pub(crate) async fn may_open(
    conn: &mut PgConnection,
    caller: &Caller,
    campaign: Option<Uuid>,
    trigger: Option<&str>,
) -> ApiResult<()> {
    if db::gives_days(conn, campaign, trigger)
        .await
        .map_err(db_error)?
    {
        require_any(conn, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    }
    Ok(())
}

/// Makes a campaign. Needs `campaigns.manage`, and `subscriptions.grant` when it gives days.
/// Audited.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    input: &CampaignInput,
) -> ApiResult<Campaign> {
    let c = checked(input, Utc::now())?;
    check_trial_length(&c, None)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, EDIT).await?;
    may_give_days(&mut conn, caller, &c).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = db::create(&mut tx, &fields(&c), caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("campaign.created", "campaign", &ids::to_text(row.id))
            .change(None, Some(audit_of(&row))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    one(&mut conn, row).await
}

/// Changes a campaign. Claims made keep what they got. A change to the trial's length counts
/// for checkouts made from now on (Polar fixed the days of one already made); a change to
/// renewal counts for checkouts made from now on too: each checkout keeps the renewal promised
/// when it was made. Needs `campaigns.manage`, and `subscriptions.grant` when it is on afterwards
/// and gives days, at once or for moving (turning one off doesn't). Audited.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &CampaignInput,
) -> ApiResult<Campaign> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, EDIT).await?;
    staff_rate_limited(state, caller)?;
    let before = db::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    // Left out, the start stays as it was (not "now").
    let c = checked(input, before.starts_at)?;
    check_trial_length(&c, Some(&before))?;
    if c.enabled {
        may_give_days(&mut conn, caller, &c).await?;
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = db::update(&mut tx, id, &fields(&c))
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("campaign.updated", "campaign", &ids::to_text(id))
            .change(Some(audit_of(&before)), Some(audit_of(&row))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    one(&mut conn, row).await
}

/// Removes a campaign nobody started a checkout for (`campaign_in_use` otherwise: turn it off
/// instead). False when it didn't exist. Needs `campaigns.manage`. Audited.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, DELETE).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(before) = db::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    match db::delete(&mut tx, id).await.map_err(db_error)? {
        Deleted::NotFound => return Ok(false),
        Deleted::InUse => {
            return Err(conflict(
                "campaign_in_use",
                "People have started claiming this campaign. Turn it off instead.",
            ));
        }
        Deleted::Gone => {}
    }
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("campaign.deleted", "campaign", &ids::to_text(id))
            .change(Some(audit_of(&before)), None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

// The signed-in account

/// The subscription claiming `row` would move, and until when it runs (ADR 0106). `None`: a
/// campaign that moves nothing, or an account without a renewing subscription.
async fn moving(
    conn: &mut PgConnection,
    account: Uuid,
    row: &CampaignRow,
) -> ApiResult<Option<DateTime<Utc>>> {
    if row.trigger != db::PROVIDER_MOVE {
        return Ok(None);
    }
    Ok(polar_db::live_of_account(conn, account)
        .await
        .map_err(db_error)?
        .and_then(|live| crate::subscription::movable(&live, "stripe")))
}

async fn offer_of(
    conn: &mut PgConnection,
    account: Uuid,
    row: &CampaignRow,
) -> ApiResult<Option<CampaignOffer>> {
    // The claim it stands on now: the next platform to claim for, else the newest (ADR 0086).
    let (_, current) = db::current_claim(conn, account, row)
        .await
        .map_err(db_error)?;
    let claim = current.as_ref();
    let claimed = claim.is_some_and(|c| c.claimed_at.is_some());
    if !claimed && !db::triggered(conn, account, row).await.map_err(db_error)? {
        return Ok(None);
    }
    let started = claim.is_some_and(|c| c.checkout_started_at.is_some());
    let state = offer_state(claimed, started);
    // A trial still to claim starts after the time the account has running (ADR 0085).
    let mut trial_starts_at = None;
    let mut first_payment_at = None;
    let mut moves = false;
    if !claimed && reward_of(&row.reward) == CampaignReward::SubscriptionTrial {
        let now = Utc::now();
        let runs_until = moving(conn, account, row).await?;
        moves = runs_until.is_some();
        let start = match runs_until {
            Some(until) => until,
            None => subs::next_start(conn, account).await.map_err(db_error)?,
        };
        let head = head_days(start, now);
        trial_starts_at = (head > 0).then(|| time(start));
        // A move is free to the moment; a new trial is as many whole days long.
        let from = if moves {
            start
        } else {
            now + Duration::days(i64::from(head))
        };
        first_payment_at = Some(time(from + length(row)));
    }
    Ok(Some(CampaignOffer {
        campaign_id: ids::to_text(row.id),
        title: row.title.clone(),
        body: row.body.clone(),
        trigger: trigger_of(&row.trigger),
        reward: reward_of(&row.reward),
        trial_days: u32::try_from(row.trial_days).unwrap_or(1),
        auto_renew: row.auto_renew,
        ends_at: row.ends_at.map(time),
        state,
        dismissed: claim.is_some_and(|c| c.dismissed_at.is_some()),
        reason: None,
        claimed_at: claim.and_then(|c| c.claimed_at).map(time),
        trial_starts_at,
        moves,
        first_payment_at,
    }))
}

/// The running campaigns the caller did the trigger of, with where it stands.
pub async fn offers(state: &AppState, caller: &Caller) -> ApiResult<Vec<CampaignOffer>> {
    let mut conn = errors::conn(state).await?;
    let rows = db::active(&mut conn).await.map_err(db_error)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for row in rows.iter().filter(|r| open_now(state, r)) {
        if let Some(offer) = offer_of(&mut conn, caller.account_id, row).await? {
            out.push(offer);
        }
    }
    Ok(out)
}

/// The move campaign waits while there is nowhere to move to (ADR 0106).
fn open_now(state: &AppState, row: &CampaignRow) -> bool {
    row.trigger != db::PROVIDER_MOVE
        || Merchant::selling(state).is_some_and(|m| m.as_str() == "stripe")
}

async fn running(state: &AppState, conn: &mut PgConnection, id: Uuid) -> ApiResult<CampaignRow> {
    let row = db::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if !row.active_at(Utc::now()) || !open_now(state, &row) {
        return Err(conflict("campaign_ended", "This offer has ended."));
    }
    Ok(row)
}

/// Hides the pop-up of a campaign for the caller; the offer stays on the subscription page.
pub async fn dismiss(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    let row = db::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let (key, _) = db::current_claim(&mut conn, caller.account_id, &row)
        .await
        .map_err(db_error)?;
    db::dismiss(&mut conn, id, caller.account_id, &key)
        .await
        .map_err(db_error)?;
    Ok(true)
}

/// Gives `row`'s days to `account` now for claim `key` ('' once; the platform linked for a
/// campaign claimed per platform, ADR 0086), unless that claim was given already: marks it
/// (`gift`), adds the period after the account's own time, gives the subscriber rewards it now
/// qualifies for, and audits `campaign.claimed`. True when it gave.
pub async fn give(
    conn: &mut PgConnection,
    account: Uuid,
    row: &CampaignRow,
    key: &str,
) -> ApiResult<bool> {
    if !db::mark_claimed(conn, row.id, account, key, "gift", None)
        .await
        .map_err(db_error)?
    {
        return Ok(false);
    }
    let days = row
        .trial_days
        .clamp(1, i32::try_from(TRIAL_DAYS_MAX).unwrap_or(1000));
    let period = subs::grant_campaign(conn, account, row.id, days, None)
        .await
        .map_err(db_error)?;
    let given = crate::subscriber_rewards::give_now(conn, account).await?;
    record_audit(
        conn,
        Some(account),
        Audit::new("campaign.claimed", "campaign", &ids::to_text(row.id)).change(
            None,
            Some(json!({
                "account_id": ids::to_text(account),
                "via": "gift",
                "claim_key": key,
                "days": days,
                "period_ends_at": time(period.ends_at),
                "cosmetics_given": given,
            })),
        ),
    )
    .await?;
    Ok(true)
}

/// Gives every running campaign that is open to `account` and not given to it yet. Called in
/// the transaction of what opened it (an imported emote, a rule that fired), so the gift
/// commits with it. Returns how many it gave.
pub async fn give_open(conn: &mut PgConnection, account: Uuid) -> ApiResult<u32> {
    let rows = db::active(conn).await.map_err(db_error)?;
    if rows.is_empty() {
        return Ok(0);
    }
    let mut given = 0;
    for row in &rows {
        // A Polar trial needs a card: its offer waits for the account to claim it.
        if reward_of(&row.reward) != CampaignReward::SubscriptionDays {
            continue;
        }
        // Each platform linked not given yet, for a campaign claimed per platform (ADR 0086).
        loop {
            let (key, claim) = db::current_claim(conn, account, row)
                .await
                .map_err(db_error)?;
            if claim.is_some_and(|c| c.claimed_at.is_some())
                || !db::triggered(conn, account, row).await.map_err(db_error)?
                || !give(conn, account, row, &key).await?
            {
                break;
            }
            given += 1;
        }
    }
    Ok(given)
}

/// [`give_open`] in a savepoint of the caller's transaction: a failure is logged and rolled
/// back, and what opened the campaign (an import) carries on without the gift; the offer then
/// stays claimable on the subscription page.
pub async fn give_open_quietly(conn: &mut PgConnection, account: Uuid) {
    let run = async {
        let mut sp = conn.begin().await.map_err(sqlx_error)?;
        give_open(&mut sp, account).await?;
        sp.commit().await.map_err(sqlx_error)
    };
    if let Err(err) = run.await {
        tracing::warn!(
            account = %ids::to_text(account),
            code = err.code,
            message = %err.message,
            "a campaign gift failed; the offer stays claimable"
        );
    }
}

// Moving to the provider that sells now (ADR 0106)

/// How long the free time of a campaign is.
pub(crate) fn length(row: &CampaignRow) -> Duration {
    Duration::days(row.trial_days.into())
}

/// The running move campaign `account` can still claim, whichever button it moves with.
pub(crate) async fn move_bonus(
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<Option<CampaignRow>> {
    for row in db::active(conn).await.map_err(db_error)? {
        if row.trigger != db::PROVIDER_MOVE {
            continue;
        }
        let (_, claim) = db::current_claim(conn, account, &row)
            .await
            .map_err(db_error)?;
        if claim.is_none_or(|c| c.claimed_at.is_none())
            && db::triggered(conn, account, &row).await.map_err(db_error)?
        {
            return Ok(Some(row));
        }
    }
    Ok(None)
}

/// A checkout that moves the account's subscription was made with campaign `id`.
pub(crate) async fn move_checkout_made(
    conn: &mut PgConnection,
    account: Uuid,
    id: Uuid,
    checkout: &str,
) -> ApiResult<()> {
    let claim = db::lock_claim(conn, id, account, "")
        .await
        .map_err(db_error)?;
    db::set_checkout(conn, id, account, "", checkout)
        .await
        .map_err(db_error)?;
    if claim.checkout_started_at.is_some() {
        return Ok(());
    }
    record_audit(
        conn,
        Some(account),
        Audit::new("campaign.claim_started", "campaign", &ids::to_text(id)).change(
            None,
            Some(json!({ "checkout_id": checkout, "claim_key": "", "via": "move" })),
        ),
    )
    .await
}

/// A subscription that moved with a campaign (from the webhook).
#[derive(Clone, Copy, Debug)]
pub struct Moved<'a> {
    pub subscription: &'a str,
    pub checkout: &'a str,
    /// Until when the old one ran, and when the new one is first charged.
    pub ran_until: DateTime<Utc>,
    pub free_until: DateTime<Utc>,
}

/// Gives the days between the two, so access lasts until the first charge. Once per claim; a
/// campaign that ended or was turned off meanwhile is still honoured. The move stands without the
/// days when one of the account's logins claimed them on another account meanwhile.
pub async fn moved(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    to: Moved<'_>,
) -> ApiResult<()> {
    let row = db::get(conn, campaign).await.map_err(db_error)?;
    if login_used(conn, account, row.as_ref()).await? {
        return Ok(());
    }
    let key = claim_key_of(conn, account, campaign, to.checkout).await?;
    if !db::mark_claimed(
        conn,
        campaign,
        account,
        &key,
        "trial",
        Some(to.subscription),
    )
    .await
    .map_err(db_error)?
    {
        return Ok(());
    }
    let max = i64::from(TRIAL_DAYS_MAX);
    let days = ((to.free_until - to.ran_until).num_hours() + 12).div_euclid(24);
    let days = i32::try_from(days.clamp(1, max)).unwrap_or(1);
    let period = subs::grant_campaign(conn, account, campaign, days, Some(to.free_until))
        .await
        .map_err(db_error)?;
    let given = crate::subscriber_rewards::give_now(conn, account).await?;
    record_audit(
        conn,
        Some(account),
        Audit::new("campaign.claimed", "campaign", &ids::to_text(campaign)).change(
            None,
            Some(json!({
                "account_id": ids::to_text(account),
                "polar_subscription_id": to.subscription,
                "via": "move",
                "claim_key": key,
                "days": days,
                "period_starts_at": time(period.starts_at),
                "period_ends_at": time(period.ends_at),
                "auto_renew": true,
                "cosmetics_given": given,
            })),
        ),
    )
    .await
}

fn unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "trial_unavailable",
        "The free trial isn't available right now. Try again later.",
    )
}

/// The checkout to hand out again when `open`, one the account can still pay, is of campaign `id`
/// and can be paid a while longer.
fn reuse(open: &polar_db::PolarSubscriptionRow, id: Uuid) -> Option<SubscriptionCheckout> {
    let fresh = open
        .checkout_expires_at
        .is_some_and(|at| at > Utc::now() + Duration::minutes(polar_db::REUSE_MARGIN_MINUTES));
    if open.campaign_id != Some(id) || !fresh {
        return None;
    }
    let url = open.checkout_url.clone()?;
    Some(answer(open.checkout_id.clone(), url, open.provider.clone()))
}

fn answer(id: String, url: String, provider: String) -> SubscriptionCheckout {
    SubscriptionCheckout {
        transaction_id: id,
        checkout_url: url,
        provider,
        gift_id: None,
    }
}

/// Claims a campaign's Polar trial (`SUBSCRIPTION_TRIAL`): checks the caller may (running
/// campaign, trigger done, not claimed, no other subscription or checkout), then hands out the
/// open checkout of this claim while Polar can still take it, or makes a new Polar trial
/// checkout (payment details taken, nothing charged). Nothing is given until the webhook says
/// the trial started. Earlier subscriptions and trials don't count against it (ADR 0081);
/// Polar's own trial rules still apply (`trial_used`). On the website only, as every start of a
/// subscription.
async fn checkout_trial(
    state: &AppState,
    caller: &Caller,
    id: Uuid,
) -> ApiResult<SubscriptionCheckout> {
    crate::subscription::website_only(caller)?;
    let merchant = Merchant::selling(state).ok_or_else(unavailable)?;
    let product = merchant
        .plan_product(subs::Plan::Monthly)
        .ok_or_else(unavailable)?
        .to_owned();
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let row = running(state, &mut conn, id).await?;
    let account = caller.account_id;
    let (key, current) = db::current_claim(&mut conn, account, &row)
        .await
        .map_err(db_error)?;
    if current.is_some_and(|c| c.claimed_at.is_some()) {
        return Err(conflict(
            "campaign_claimed",
            "You've claimed this offer already.",
        ));
    }
    if !db::triggered(&mut conn, account, &row)
        .await
        .map_err(db_error)?
    {
        return Err(not_triggered(&row));
    }
    if polar_db::live_of_account(&mut conn, account)
        .await
        .map_err(db_error)?
        .is_some()
    {
        return Err(conflict(
            "already_subscribed",
            "You already have a subscription.",
        ));
    }
    // This claim's own checkout is handed out again while it stays payable; any other makes room
    // or blocks the claim (one payable subscription checkout per account).
    let seen = polar_db::payable_checkout_of_account(&mut conn, account)
        .await
        .map_err(db_error)?;
    if let Some(again) = seen.as_ref().and_then(|open| reuse(open, id)) {
        return Ok(again);
    }
    // The trial goes after the time the account has running (gifted, given or paid days that
    // aren't a live subscription): Polar's trial is that much longer, so the first charge lands
    // after both (ADR 0085).
    let start = subs::next_start(&mut conn, account)
        .await
        .map_err(db_error)?;
    let head = head_days(start, Utc::now());
    let days = u32::try_from(row.trial_days)
        .unwrap_or(1)
        .saturating_add(head);
    check_free_time(&merchant, days)?;
    // No connection is held while the provider answers.
    drop(conn);
    let mut known = None;
    if let Some(open) = seen {
        if open.provider == "polar" && open.campaign_id == Some(id) {
            // This claim's, about to run out.
            known = Some(open.checkout_id);
        } else {
            crate::subscription::make_room(state, &open).await?;
        }
    }
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/subscription?campaign={{CHECKOUT_ID}}");
    let made = merchant
        .trial_checkout(
            &product,
            &ids::to_text(account),
            &origin,
            &success,
            days,
            "campaign",
            None,
        )
        .await;
    let checkout = match made {
        // Without a trial it would charge the full price at once: never handed out.
        Ok(c) if c.trial && c.url.is_some() => c,
        Ok(c) if c.url.is_some() => {
            return Err(conflict(
                "trial_used",
                "This account can't start a free trial (it may have had one before). Subscribe on the subscription page instead.",
            ));
        }
        Ok(_) => return Err(provider_error(&"no usable checkout link")),
        Err(err) => return Err(provider_error(&err)),
    };
    let url = checkout.url.clone().unwrap_or_default();
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let claim = db::lock_claim(&mut tx, id, account, &key)
        .await
        .map_err(db_error)?;
    if claim.claimed_at.is_some() {
        // Claimed meanwhile (an older checkout finished): this one is never handed out.
        return Err(conflict(
            "campaign_claimed",
            "You've claimed this offer already.",
        ));
    }
    // Another call made a checkout while Polar answered this one (the claim's lock serialises
    // them from here on): that one is handed out and this one never is, or it blocks the claim.
    // The account and the campaign are found by this ID when the trial starts. A checkout that
    // isn't saved is never handed out.
    let other = polar_db::insert_only_pending(
        &mut tx,
        account,
        polar_db::NewCheckout {
            provider: merchant.as_str(),
            checkout_id: &checkout.id,
            currency: checkout.currency.as_deref(),
            url: Some(&url),
            expires_at: checkout.expires_at,
            plan: subs::Plan::Monthly,
            product_id: &product,
            trial_code_id: None,
            campaign_id: Some(id),
            // The renewal promised now; a later change to the campaign doesn't change it.
            auto_renew: Some(row.auto_renew),
            trial_head_days: Some(i32::try_from(head).unwrap_or(i32::MAX)),
            moves_from: None,
        },
        known.as_deref(),
    )
    .await
    .map_err(db_error)?;
    if let Some(open) = other {
        return reuse(&open, id).ok_or_else(crate::subscription::checkout_open);
    }
    db::set_checkout(&mut tx, id, account, &key, &checkout.id)
        .await
        .map_err(db_error)?;
    if claim.checkout_started_at.is_none() {
        record_audit(
            &mut tx,
            Some(account),
            Audit::new("campaign.claim_started", "campaign", &ids::to_text(id)).change(
                None,
                Some(json!({
                    "checkout_id": checkout.id,
                    "trial_days": row.trial_days,
                    "trial_head_days": head,
                    "claim_key": key,
                })),
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(answer(checkout.id, url, merchant.as_str().to_owned()))
}

/// Takes an offer the caller can still take. Days (`SUBSCRIPTION_DAYS`, an import made before
/// the campaign started, or a gift that failed at the time) are given at once; a Polar trial
/// answers the checkout to open. Answers the offer as it now is.
pub async fn claim(state: &AppState, caller: &Caller, id: &str) -> ApiResult<CampaignClaim> {
    let id = parse_id(id)?;
    let account = caller.account_id;
    let checkout = {
        let mut conn = errors::conn(state).await?;
        let row = running(state, &mut conn, id).await?;
        if moving(&mut conn, account, &row).await?.is_some() {
            // Its subscription at the old provider moves along (ADR 0106).
            if !db::triggered(&mut conn, account, &row)
                .await
                .map_err(db_error)?
            {
                return Err(not_triggered(&row));
            }
            drop(conn);
            Some(crate::subscription::move_over(state, caller, None).await?)
        } else if reward_of(&row.reward) == CampaignReward::SubscriptionTrial {
            drop(conn);
            Some(checkout_trial(state, caller, id).await?)
        } else {
            None
        }
    };
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = running(state, &mut tx, id).await?;
    if checkout.is_none() {
        limited(state, AccountLimit::Checkout, caller)?;
        if !db::triggered(&mut tx, account, &row)
            .await
            .map_err(db_error)?
        {
            return Err(not_triggered(&row));
        }
        let (key, _) = db::current_claim(&mut tx, account, &row)
            .await
            .map_err(db_error)?;
        if !give(&mut tx, account, &row, &key).await? {
            return Err(conflict(
                "campaign_claimed",
                "You've claimed this offer already.",
            ));
        }
    }
    let offer = offer_of(&mut tx, account, &row)
        .await?
        .ok_or_else(not_found)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(CampaignClaim { offer, checkout })
}

// The webhook (called from `shop::polar_sub`, in its transaction)

/// A campaign trial as Polar started it (from the webhook).
#[derive(Clone, Copy, Debug)]
pub struct StartedTrial<'a> {
    /// Polar's subscription, and the checkout it came from.
    pub subscription: &'a str,
    pub checkout: &'a str,
    /// The trial's days as Polar set them, if it named an end.
    pub days: Option<i32>,
    /// When Polar's trial ends (the first charge), if it named one.
    pub ends_at: Option<DateTime<Utc>>,
    /// The days of running time the trial was put after at checkout (ADR 0085).
    pub head_days: Option<i32>,
    /// The renewal promised at checkout; `None` does not renew.
    pub auto_renew: Option<bool>,
}

/// Polar says the subscription of a campaign's trial checkout started its trial: marks the
/// claim, gives a period of the trial's days ([`trial_days_given`]: Polar's less the running
/// time it was put after, else the campaign's) queued after the time the account has, and when
/// it was put after running time the account still has, lasting until Polar's trial ends
/// (ADR 0085), gives the subscriber rewards the account now qualifies for, and, unless the
/// checkout was made with renewal on (`auto_renew`, the campaign's setting when the checkout was
/// made; `None` does not renew), queues the worker job that sets the subscription to end with the
/// trial.
/// Once per claim. A campaign that ended or was turned off meanwhile is still honoured: the
/// person finished the checkout. A claim already claimed (an older checkout of it finished
/// first, or the days were given meanwhile) gets nothing, and the new subscription is revoked
/// at Polar. Other subscription time doesn't count against it (ADR 0081): the trial's days
/// queue after it.
pub async fn trial_started(
    _state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    trial: StartedTrial<'_>,
) -> ApiResult<()> {
    let StartedTrial {
        subscription,
        checkout,
        days,
        ends_at,
        head_days,
        auto_renew,
    } = trial;
    let row = db::get(conn, campaign).await.map_err(db_error)?;
    let key = claim_key_of(conn, account, campaign, checkout).await?;
    let claim = db::lock_claim(conn, campaign, account, &key)
        .await
        .map_err(db_error)?;
    if claim.claimed_at.is_some() || login_used(conn, account, row.as_ref()).await? {
        return refuse(conn, account, campaign, subscription, "campaign_claimed").await;
    }
    db::mark_claimed(conn, campaign, account, &key, "trial", Some(subscription))
        .await
        .map_err(db_error)?;
    let days = trial_days_given(days, head_days, row.as_ref().map(|r| r.trial_days));
    // Put after running time that is still there (a day less of it at most since the checkout):
    // access lasts until Polar's first charge, never shorter. The time the account had is left as
    // it was, so cancelling during the trial keeps it. When that time is gone (a refund took it
    // back), the trial gives its own days only.
    let start = subs::next_start(conn, account).await.map_err(db_error)?;
    let running = i64::from(self::head_days(start, Utc::now()));
    let head = i64::from(head_days.unwrap_or(0));
    let until = ends_at.filter(|_| head > 0 && running + 1 >= head);
    let period = subs::grant_campaign(conn, account, campaign, days, until)
        .await
        .map_err(db_error)?;
    let given = crate::subscriber_rewards::give_now(conn, account).await?;
    let renews = auto_renew.unwrap_or(false);
    if renews {
        polar_db::stop_if_closed(conn, account, subscription)
            .await
            .map_err(db_error)?;
        subs::cover_renewal(conn, account, ends_at.unwrap_or(period.ends_at))
            .await
            .map_err(db_error)?;
    } else {
        polar_db::queue_revoke(
            conn,
            account,
            subscription,
            "campaign_trial",
            "cancel",
            None,
        )
        .await
        .map_err(db_error)?;
    }
    record_audit(
        conn,
        Some(account),
        Audit::new("campaign.claimed", "campaign", &ids::to_text(campaign)).change(
            None,
            Some(json!({
                "account_id": ids::to_text(account),
                "polar_subscription_id": subscription,
                "via": "trial",
                "claim_key": key,
                "days": days,
                "trial_head_days": head_days,
                "period_starts_at": time(period.starts_at),
                "period_ends_at": time(period.ends_at),
                "auto_renew": renews,
                "cosmetics_given": given,
            })),
        ),
    )
    .await
}

/// Whether one of the account's logins claimed the campaign on another account since the checkout
/// was made (ADR 0082). Other finished checkouts of the campaign wait until this one is through.
async fn login_used(
    conn: &mut PgConnection,
    account: Uuid,
    row: Option<&CampaignRow>,
) -> ApiResult<bool> {
    let Some(row) = row else {
        return Ok(false);
    };
    db::lock_claims(conn, row.id).await.map_err(db_error)?;
    db::login_claimed(conn, account, row)
        .await
        .map_err(db_error)
}

/// The claim a campaign's trial checkout was made for (ADR 0086): the claim whose latest
/// checkout it is, else the one the account acts on now.
async fn claim_key_of(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    checkout: &str,
) -> ApiResult<String> {
    if let Some(key) = db::key_of_checkout(conn, campaign, account, checkout)
        .await
        .map_err(db_error)?
    {
        return Ok(key);
    }
    let Some(row) = db::get(conn, campaign).await.map_err(db_error)? else {
        return Ok(String::new());
    };
    Ok(db::current_claim(conn, account, &row)
        .await
        .map_err(db_error)?
        .0)
}

/// A campaign trial the webhook won't honour (`reason`: `campaign_claimed`): nothing is given, the subscription is revoked at Polar by the
/// worker job (a trial, so nothing was charged), and `campaign.claim_refused` is audited.
async fn refuse(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    subscription: &str,
    reason: &str,
) -> ApiResult<()> {
    polar_db::queue_revoke(conn, account, subscription, reason, "revoke", None)
        .await
        .map_err(db_error)?;
    record_audit(
        conn,
        Some(account),
        Audit::new(
            "campaign.claim_refused",
            "campaign",
            &ids::to_text(campaign),
        )
        .change(
            None,
            Some(json!({
                "account_id": ids::to_text(account),
                "polar_subscription_id": subscription,
                "reason": reason,
                "revoke": "queued",
            })),
        ),
    )
    .await
}

/// A campaign's trial checkout whose first month was paid (Polar gave no trial): the claim is
/// marked claimed by payment so the offer goes away; the payment's own period is added by the
/// order as for any subscription, and nothing more is given or cancelled.
pub async fn paid_instead(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    subscription: &str,
    checkout: &str,
) -> ApiResult<()> {
    let key = claim_key_of(conn, account, campaign, checkout).await?;
    if db::mark_claimed(conn, campaign, account, &key, "paid", Some(subscription))
        .await
        .map_err(db_error)?
    {
        record_audit(
            conn,
            Some(account),
            Audit::new("campaign.claimed", "campaign", &ids::to_text(campaign)).change(
                None,
                Some(json!({
                    "account_id": ids::to_text(account),
                    "polar_subscription_id": subscription,
                    "via": "paid",
                })),
            ),
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> CampaignInput {
        CampaignInput {
            name: "Import trial".into(),
            title: "Your first month is on us".into(),
            body: None,
            trigger: CampaignTrigger::EmoteImport,
            reward: None,
            trial_days: 30,
            auto_renew: None,
            enabled: None,
            starts_at: None,
            ends_at: None,
            note: None,
            repeat: None,
        }
    }

    #[test]
    fn a_campaign_is_checked() {
        let now = Utc::now();
        let c = checked(&input(), now).unwrap();
        assert_eq!(c.starts_at, now);
        assert!(!c.auto_renew, "renewal is off unless asked for");
        assert!(!c.enabled, "a new campaign starts off");
        assert_eq!(c.trial_days, 30);
        assert_eq!(
            c.reward,
            CampaignReward::SubscriptionDays,
            "days unless asked"
        );
        // Days never renew; a Polar trial keeps the switch.
        let renewing_days = CampaignInput {
            auto_renew: Some(true),
            ..input()
        };
        assert!(!checked(&renewing_days, now).unwrap().auto_renew);
        let renewing_trial = CampaignInput {
            reward: Some(CampaignReward::SubscriptionTrial),
            auto_renew: Some(true),
            ..input()
        };
        assert!(checked(&renewing_trial, now).unwrap().auto_renew);
        let bad_days = CampaignInput {
            trial_days: 1001,
            ..input()
        };
        assert_eq!(checked(&bad_days, now).unwrap_err().code, "bad_days");
        let zero = CampaignInput {
            trial_days: 0,
            ..input()
        };
        assert_eq!(checked(&zero, now).unwrap_err().code, "bad_days");
        let blank = CampaignInput {
            name: "  ".into(),
            ..input()
        };
        assert_eq!(checked(&blank, now).unwrap_err().code, "bad_name");
        let early = CampaignInput {
            starts_at: Some("2027-02-01T00:00:00Z".into()),
            ends_at: Some("2027-01-01T00:00:00Z".into()),
            ..input()
        };
        assert_eq!(checked(&early, now).unwrap_err().code, "bad_end_time");
        let odd = CampaignInput {
            ends_at: Some("tomorrow".into()),
            ..input()
        };
        assert_eq!(checked(&odd, now).unwrap_err().code, "bad_time");
    }

    #[test]
    fn a_new_trial_is_as_long_as_a_checkout_takes() {
        let now = Utc::now();
        let of = |days, reward| {
            let input = CampaignInput {
                trial_days: days,
                reward: Some(reward),
                ..input()
            };
            checked(&input, now).unwrap()
        };
        use CampaignReward::{SubscriptionDays, SubscriptionTrial};
        fn code(c: &Checked, before: Option<&CampaignRow>) -> Option<&'static str> {
            check_trial_length(c, before).err().map(|e| e.code)
        }
        assert_eq!(code(&of(730, SubscriptionTrial), None), None);
        assert_eq!(code(&of(731, SubscriptionTrial), None), Some("bad_days"));
        // Days given at once need no checkout.
        assert_eq!(code(&of(1000, SubscriptionDays), None), None);
        // One from before the limit can be turned off with the days it has, and not made longer.
        let before = CampaignRow {
            id: ids::new_id(),
            name: "Old".into(),
            title: "Old".into(),
            body: None,
            trigger: "emote_import".into(),
            reward: SubscriptionTrial.as_str().into(),
            trial_days: 900,
            auto_renew: true,
            enabled: true,
            starts_at: now,
            ends_at: None,
            note: None,
            created_by: None,
            created_at: now,
            updated_at: now,
            repeat: "once".into(),
        };
        assert_eq!(code(&of(900, SubscriptionTrial), Some(&before)), None);
        assert!(code(&of(901, SubscriptionTrial), Some(&before)).is_some());
        let days = CampaignRow {
            reward: SubscriptionDays.as_str().into(),
            ..before
        };
        assert!(code(&of(900, SubscriptionTrial), Some(&days)).is_some());
    }

    #[test]
    fn only_a_rule_campaign_is_claimed_per_platform() {
        let now = Utc::now();
        let per = |trigger| CampaignInput {
            trigger,
            repeat: Some(CampaignRepeat::PerTrigger),
            ..input()
        };
        let err = checked(&per(CampaignTrigger::EmoteImport), now).unwrap_err();
        assert_eq!(err.code, "bad_repeat");
        assert_eq!(
            checked(&per(CampaignTrigger::Rules), now).unwrap().repeat,
            CampaignRepeat::PerTrigger
        );
        assert_eq!(checked(&input(), now).unwrap().repeat, CampaignRepeat::Once);
    }

    #[test]
    fn a_move_campaign_is_always_a_trial_that_renews() {
        let c = checked(
            &CampaignInput {
                trigger: CampaignTrigger::ProviderMove,
                reward: Some(CampaignReward::SubscriptionDays),
                auto_renew: Some(false),
                ..input()
            },
            Utc::now(),
        )
        .unwrap();
        assert_eq!(c.reward, CampaignReward::SubscriptionTrial);
        assert!(c.auto_renew);
    }

    #[test]
    fn claimed_wins_then_a_started_checkout() {
        use CampaignOfferState::*;
        assert_eq!(offer_state(true, true), Claimed);
        assert_eq!(offer_state(false, true), Pending);
        assert_eq!(offer_state(false, false), Eligible);
    }

    #[test]
    fn running_time_is_counted_in_whole_days_rounded_up() {
        let now = Utc::now();
        assert_eq!(head_days(now, now), 0);
        assert_eq!(head_days(now - Duration::days(2), now), 0);
        assert_eq!(head_days(now + Duration::seconds(1), now), 1);
        assert_eq!(head_days(now + Duration::days(10), now), 10);
        assert_eq!(
            head_days(now + Duration::days(10) - Duration::seconds(5), now),
            10
        );
        assert_eq!(head_days(now + Duration::hours(241), now), 11);
    }

    #[test]
    fn a_trial_gives_polars_days_less_the_running_time() {
        // Put after 10 days: Polar's 40 days give the campaign's 30.
        assert_eq!(trial_days_given(Some(40), Some(10), Some(30)), 30);
        // Nothing ran, or a row from before: Polar's days as they are.
        assert_eq!(trial_days_given(Some(30), Some(0), Some(14)), 30);
        assert_eq!(trial_days_given(Some(30), None, Some(14)), 30);
        // Polar named no end: the campaign's days.
        assert_eq!(trial_days_given(None, Some(10), Some(14)), 14);
        assert_eq!(trial_days_given(None, None, None), 1);
        // Never below a day nor above Polar's longest trial.
        assert_eq!(trial_days_given(Some(5), Some(10), Some(30)), 1);
        assert_eq!(trial_days_given(Some(5000), None, None), 1000);
    }
}
