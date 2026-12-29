//! Campaigns (ADR 0056, 0081): staff reward accounts that did something (a trigger, for now
//! "imported emotes") with something (a reward: free subscription days given at once, or a free
//! trial of the subscription through Polar).
//!
//! - Eligibility is worked out on every read from the trigger rules' fires ([`triggered`], ADR
//!   0060); nothing else is stored until the account acts. One claim per account and campaign.
//! - `campaign_claims` holds one row per account and campaign once it dismisses the offer, starts
//!   a checkout or is given the days; it is marked claimed when the days are given (`gift`) or
//!   when Polar says the trial started (`trial`, `paid`).
//! - A campaign is claimed once per account ([`REPEAT_ONCE`]), or once per key a rule fired with
//!   ([`REPEAT_PER_TRIGGER`], ADR 0086: the platform of `account.linked`). Claims carry that key
//!   (`claim_key`, '' for once); [`current_claim`] says which key the account acts on now.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

/// Free subscription days, given at once with no checkout (ADR 0081).
pub const REWARD_DAYS: &str = "subscription_days";
/// A free trial of the monthly subscription, through Polar's checkout (a card on file).
pub const REWARD_TRIAL: &str = "subscription_trial";
/// The trigger of the campaign for moving to the provider that sells now (ADR 0106).
pub const PROVIDER_MOVE: &str = "provider_move";
/// One claim per account and campaign.
pub const REPEAT_ONCE: &str = "once";
/// One claim per key a rule opening the campaign fired with (ADR 0086).
pub const REPEAT_PER_TRIGGER: &str = "per_trigger";

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct CampaignRow {
    pub id: Uuid,
    pub name: String,
    pub title: String,
    pub body: Option<String>,
    pub trigger: String,
    pub reward: String,
    pub trial_days: i32,
    pub auto_renew: bool,
    pub enabled: bool,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// [`REPEAT_ONCE`] or [`REPEAT_PER_TRIGGER`].
    pub repeat: String,
}

impl CampaignRow {
    /// On, started, and not ended at `now`.
    pub fn active_at(&self, now: DateTime<Utc>) -> bool {
        is_active(self.enabled, self.starts_at, self.ends_at, now)
    }
}

/// Whether a campaign takes claims at `now`: switched on, started, not ended.
pub fn is_active(
    enabled: bool,
    starts_at: DateTime<Utc>,
    ends_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    enabled && starts_at <= now && ends_at.is_none_or(|e| e > now)
}

const CAMPAIGN: &str = "id, name, title, body, trigger, reward, trial_days, auto_renew, enabled,
    starts_at, ends_at, note, created_by, created_at, updated_at, repeat";

/// What a campaign is to be.
#[derive(Clone, Debug)]
pub struct CampaignFields<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub body: Option<&'a str>,
    pub trigger: &'a str,
    /// [`REWARD_DAYS`] or [`REWARD_TRIAL`].
    pub reward: &'a str,
    pub trial_days: i32,
    pub auto_renew: bool,
    pub enabled: bool,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
    pub note: Option<&'a str>,
    /// [`REPEAT_ONCE`] or [`REPEAT_PER_TRIGGER`].
    pub repeat: &'a str,
}

/// Every campaign, newest first.
pub async fn list(conn: &mut PgConnection) -> DbResult<Vec<CampaignRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CAMPAIGN} FROM campaigns ORDER BY created_at DESC, id DESC"
    ))
    .fetch_all(conn)
    .await?)
}

/// Whether `campaign`, or any campaign with this `trigger`, gives subscription days: at once, or on
/// top of the time that is moved ([`PROVIDER_MOVE`]).
pub async fn gives_days(
    conn: &mut PgConnection,
    campaign: Option<Uuid>,
    trigger: Option<&str>,
) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campaigns
                         WHERE (reward = 'subscription_days' OR trigger = $3)
                           AND (id = $1 OR trigger = $2))",
    )
    .bind(campaign)
    .bind(trigger)
    .bind(PROVIDER_MOVE)
    .fetch_one(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<CampaignRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {CAMPAIGN} FROM campaigns WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// The campaigns that take claims now, oldest first.
pub async fn active(conn: &mut PgConnection) -> DbResult<Vec<CampaignRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CAMPAIGN} FROM campaigns
          WHERE enabled AND starts_at <= now() AND (ends_at IS NULL OR ends_at > now())
          ORDER BY starts_at, id"
    ))
    .fetch_all(conn)
    .await?)
}

pub async fn create(
    conn: &mut PgConnection,
    fields: &CampaignFields<'_>,
    created_by: Uuid,
) -> DbResult<CampaignRow> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO campaigns (id, name, title, body, trigger, reward, trial_days, auto_renew,
                                enabled, starts_at, ends_at, note, created_by, repeat)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING {CAMPAIGN}"
    ))
    .bind(new_id())
    .bind(fields.name)
    .bind(fields.title)
    .bind(fields.body)
    .bind(fields.trigger)
    .bind(fields.reward)
    .bind(fields.trial_days)
    .bind(fields.auto_renew)
    .bind(fields.enabled)
    .bind(fields.starts_at)
    .bind(fields.ends_at)
    .bind(fields.note)
    .bind(created_by)
    .bind(fields.repeat)
    .fetch_one(conn)
    .await?)
}

/// Changes a campaign. `None` when it doesn't exist.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    fields: &CampaignFields<'_>,
) -> DbResult<Option<CampaignRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE campaigns
            SET name = $2, title = $3, body = $4, trigger = $5, trial_days = $6, auto_renew = $7,
                enabled = $8, starts_at = $9, ends_at = $10, note = $11, reward = $12,
                repeat = $13, updated_at = now()
          WHERE id = $1
          RETURNING {CAMPAIGN}"
    ))
    .bind(id)
    .bind(fields.name)
    .bind(fields.title)
    .bind(fields.body)
    .bind(fields.trigger)
    .bind(fields.trial_days)
    .bind(fields.auto_renew)
    .bind(fields.enabled)
    .bind(fields.starts_at)
    .bind(fields.ends_at)
    .bind(fields.note)
    .bind(fields.reward)
    .bind(fields.repeat)
    .fetch_optional(conn)
    .await?)
}

/// What [`delete`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deleted {
    Gone,
    NotFound,
    /// Someone started a checkout for it: it is kept (turn it off instead).
    InUse,
}

/// Removes a campaign nobody started a checkout for (dismissals go with it).
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<Deleted> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM campaigns WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if found.is_none() {
        return Ok(Deleted::NotFound);
    }
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campaign_claims
                         WHERE campaign_id = $1 AND checkout_started_at IS NOT NULL)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    if used {
        return Ok(Deleted::InUse);
    }
    sqlx::query("DELETE FROM campaigns WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(Deleted::Gone)
}

// Eligibility

/// Whether the account did a campaign's trigger: a rule that opens it fired for the account
/// (ADR 0060; the trigger `emote_import` became the seeded rule `emote-import`). A campaign
/// counts once per login too: a login that was on another account it was given to doesn't open
/// it again ([`login_claimed`]). The move campaign has no rules: it reads who can move, and counts
/// once per login like any other.
pub async fn triggered(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: &CampaignRow,
) -> DbResult<bool> {
    let did = if campaign.trigger == PROVIDER_MOVE {
        crate::polar_subscriptions::can_move(conn, account).await?
    } else {
        crate::campaign_rules::opens(conn, account, campaign.id, &campaign.trigger).await?
    };
    Ok(did && !login_claimed(conn, account, campaign).await?)
}

/// Whether a login of the account was, at any time, also on another account that claimed the
/// campaign (ADR 0082): any login it ever had, so that unlinking one opens nothing again. A
/// campaign claimed once per platform linked asks for a new login each time (ADR 0086), so there
/// only the logins the account has now count. The claims of an erased account are gone; the logins
/// it had when it claimed are kept.
pub async fn login_claimed(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: &CampaignRow,
) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "WITH mine AS (
             SELECT key FROM account_login_history
              WHERE account_id = $1
                AND ($3 OR key IN (SELECT identity_ledger_key(platform, platform_user_id)
                                     FROM identities WHERE account_id = $1)))
         SELECT EXISTS (SELECT 1 FROM mine
                          JOIN account_login_history theirs
                            ON theirs.key = mine.key AND theirs.account_id <> $1
                          JOIN campaign_claims c ON c.account_id = theirs.account_id
                         WHERE c.campaign_id = $2 AND c.claimed_at IS NOT NULL)
             OR EXISTS (SELECT 1 FROM mine
                          JOIN campaign_claim_logins l ON l.key = mine.key
                         WHERE l.campaign_id = $2 AND l.account_id <> $1)",
    )
    .bind(account)
    .bind(campaign.id)
    .bind(campaign.repeat != REPEAT_PER_TRIGGER)
    .fetch_one(conn)
    .await?)
}

/// Per campaign: the accounts that did its trigger (for the admin counts).
pub async fn triggered_counts(conn: &mut PgConnection) -> DbResult<HashMap<Uuid, i64>> {
    let mut counts = crate::campaign_rules::opened_counts(conn).await?;
    let moves: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM campaigns WHERE trigger = $1")
        .bind(PROVIDER_MOVE)
        .fetch_all(&mut *conn)
        .await?;
    for id in moves {
        let n = crate::polar_subscriptions::can_move_count(conn, id).await?;
        counts.insert(id, n);
    }
    Ok(counts)
}

// Claims

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct ClaimRow {
    pub campaign_id: Uuid,
    pub account_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub dismissed_at: Option<DateTime<Utc>>,
    pub checkout_id: Option<String>,
    pub checkout_started_at: Option<DateTime<Utc>>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub claimed_via: Option<String>,
    pub polar_subscription_id: Option<String>,
    /// The trigger occurrence it is for (ADR 0086): the platform linked; '' for a campaign
    /// claimed once.
    pub claim_key: String,
}

const CLAIM: &str = "campaign_id, account_id, created_at, dismissed_at, checkout_id,
    checkout_started_at, claimed_at, claimed_via, polar_subscription_id, claim_key";

/// Per campaign: accounts that started a checkout, and accounts that claimed.
pub async fn claim_counts(conn: &mut PgConnection) -> DbResult<HashMap<Uuid, (i64, i64)>> {
    let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT campaign_id,
                count(*) FILTER (WHERE checkout_started_at IS NOT NULL),
                count(*) FILTER (WHERE claimed_at IS NOT NULL)
           FROM campaign_claims GROUP BY campaign_id",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(id, s, c)| (id, (s, c))).collect())
}

/// The account's claim rows of a campaign, oldest first.
pub async fn claims_of(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
) -> DbResult<Vec<ClaimRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CLAIM} FROM campaign_claims
          WHERE campaign_id = $1 AND account_id = $2
          ORDER BY created_at, claim_key"
    ))
    .bind(campaign)
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Which key an account acts on for a campaign ([`next_key`]), from its claims and the keys
/// fired for it: the first fired key not claimed yet; else the key of its newest claim. A
/// `once` campaign, or one no rule fired a key for, has the key ''.
pub fn pick_key(repeat: &str, fired: &[String], claims: &[ClaimRow]) -> String {
    if repeat != REPEAT_PER_TRIGGER || fired.is_empty() {
        return String::new();
    }
    let claimed = |k: &str| {
        claims
            .iter()
            .any(|c| c.claim_key == k && c.claimed_at.is_some())
    };
    if let Some(open) = fired.iter().find(|k| !claimed(k)) {
        return open.clone();
    }
    claims
        .iter()
        .filter(|c| c.claimed_at.is_some())
        .max_by_key(|c| c.claimed_at)
        .map(|c| c.claim_key.clone())
        .unwrap_or_default()
}

/// The key the account acts on for `campaign` now ([`pick_key`]) and its claim row, if any.
pub async fn current_claim(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: &CampaignRow,
) -> DbResult<(String, Option<ClaimRow>)> {
    let fired = if campaign.repeat == REPEAT_PER_TRIGGER {
        crate::campaign_rules::fired_keys(conn, account, campaign.id, &campaign.trigger).await?
    } else {
        Vec::new()
    };
    let claims = claims_of(conn, campaign.id, account).await?;
    let key = pick_key(&campaign.repeat, &fired, &claims);
    let row = claims.into_iter().find(|c| c.claim_key == key);
    Ok((key, row))
}

/// The key of the claim a Polar checkout was made for, if that checkout is still its latest.
pub async fn key_of_checkout(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
    checkout_id: &str,
) -> DbResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT claim_key FROM campaign_claims
          WHERE campaign_id = $1 AND account_id = $2 AND checkout_id = $3",
    )
    .bind(campaign)
    .bind(account)
    .bind(checkout_id)
    .fetch_optional(conn)
    .await?)
}

/// The account's claim of a campaign, made when missing, locked for the transaction.
pub async fn lock_claim(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
    key: &str,
) -> DbResult<ClaimRow> {
    sqlx::query(
        "INSERT INTO campaign_claims (campaign_id, account_id, claim_key) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(campaign)
    .bind(account)
    .bind(key)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as(&format!(
        "SELECT {CLAIM} FROM campaign_claims
          WHERE campaign_id = $1 AND account_id = $2 AND claim_key = $3 FOR UPDATE"
    ))
    .bind(campaign)
    .bind(account)
    .bind(key)
    .fetch_one(conn)
    .await?)
}

/// The account put the offer away; it stays reachable from the subscription page.
pub async fn dismiss(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
    key: &str,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO campaign_claims (campaign_id, account_id, claim_key, dismissed_at)
         VALUES ($1, $2, $3, now())
         ON CONFLICT (campaign_id, account_id, claim_key)
         DO UPDATE SET dismissed_at = coalesce(campaign_claims.dismissed_at, now())",
    )
    .bind(campaign)
    .bind(account)
    .bind(key)
    .execute(conn)
    .await?;
    Ok(())
}

/// A checkout was made for the claim: it is the one the webhook looks for, and the claim reads
/// "started" from the first one on.
pub async fn set_checkout(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
    key: &str,
    checkout_id: &str,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE campaign_claims
            SET checkout_id = $3, checkout_started_at = coalesce(checkout_started_at, now())
          WHERE campaign_id = $1 AND account_id = $2 AND claim_key = $4",
    )
    .bind(campaign)
    .bind(account)
    .bind(checkout_id)
    .bind(key)
    .execute(conn)
    .await?;
    Ok(())
}

/// Holds back every other finished checkout of `campaign` until this transaction ends, so that
/// [`login_claimed`] counts one that comes in at the same moment.
pub async fn lock_claims(conn: &mut PgConnection, campaign: Uuid) -> DbResult<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('campaign_claims:' || $1::text, 0))",
    )
    .bind(campaign)
    .execute(conn)
    .await?;
    Ok(())
}

/// Marks the claim claimed (`via`: `gift`, given at once (ADR 0081); `trial` or `paid`, from a
/// Polar checkout made before it). False when it was claimed before (the caller gives nothing
/// again). Makes the row when it is missing.
pub async fn mark_claimed(
    conn: &mut PgConnection,
    campaign: Uuid,
    account: Uuid,
    key: &str,
    via: &str,
    polar_subscription_id: Option<&str>,
) -> DbResult<bool> {
    let claim = lock_claim(conn, campaign, account, key).await?;
    if claim.claimed_at.is_some() {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE campaign_claims
            SET claimed_at = now(), claimed_via = $3, polar_subscription_id = $4,
                checkout_started_at = coalesce(checkout_started_at, now())
          WHERE campaign_id = $1 AND account_id = $2 AND claim_key = $5",
    )
    .bind(campaign)
    .bind(account)
    .bind(via)
    .bind(polar_subscription_id)
    .bind(key)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO campaign_claim_logins (campaign_id, key, account_id)
         SELECT $1, key, account_id FROM account_login_history WHERE account_id = $2
         ON CONFLICT DO NOTHING",
    )
    .bind(campaign)
    .bind(account)
    .execute(conn)
    .await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn claim(key: &str, claimed: Option<&str>) -> ClaimRow {
        ClaimRow {
            campaign_id: Uuid::nil(),
            account_id: Uuid::nil(),
            created_at: at("2027-01-01T00:00:00Z"),
            dismissed_at: None,
            checkout_id: None,
            checkout_started_at: None,
            claimed_at: claimed.map(at),
            claimed_via: claimed.map(|_| "gift".to_owned()),
            polar_subscription_id: None,
            claim_key: key.to_owned(),
        }
    }

    #[test]
    fn a_claim_key_is_the_first_fired_platform_not_claimed() {
        let keys = |k: &[&str]| k.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // Once, or nothing keyed fired: one claim, key ''.
        assert_eq!(pick_key(REPEAT_ONCE, &keys(&["kick"]), &[]), "");
        assert_eq!(pick_key(REPEAT_PER_TRIGGER, &[], &[]), "");
        // Kick linked: Kick to claim; once claimed, Discord linked later opens Discord.
        assert_eq!(pick_key(REPEAT_PER_TRIGGER, &keys(&["kick"]), &[]), "kick");
        let kick = claim("kick", Some("2027-01-02T00:00:00Z"));
        assert_eq!(
            pick_key(
                REPEAT_PER_TRIGGER,
                &keys(&["kick", "discord"]),
                std::slice::from_ref(&kick)
            ),
            "discord"
        );
        // Dismissed or started but not claimed still counts as open.
        assert_eq!(
            pick_key(REPEAT_PER_TRIGGER, &keys(&["kick"]), &[claim("kick", None)]),
            "kick"
        );
        // Everything claimed: the newest claim.
        let discord = claim("discord", Some("2027-01-05T00:00:00Z"));
        assert_eq!(
            pick_key(
                REPEAT_PER_TRIGGER,
                &keys(&["kick", "discord"]),
                &[kick, discord]
            ),
            "discord"
        );
    }

    #[test]
    fn a_campaign_takes_claims_only_while_on_and_inside_its_window() {
        let start = at("2027-01-01T00:00:00Z");
        let end = Some(at("2027-02-01T00:00:00Z"));
        assert!(is_active(true, start, end, at("2027-01-15T00:00:00Z")));
        assert!(is_active(true, start, None, at("2030-01-15T00:00:00Z")));
        assert!(
            !is_active(false, start, end, at("2027-01-15T00:00:00Z")),
            "off"
        );
        assert!(
            !is_active(true, start, end, at("2026-12-31T23:59:59Z")),
            "not started"
        );
        assert!(
            !is_active(true, start, end, at("2027-02-01T00:00:00Z")),
            "ended"
        );
    }
}
