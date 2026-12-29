//! Campaign trigger rules (ADR 0060): the rules staff import as JSON, the accounts each one fired
//! for, the eligibility a campaign reads from them, and the counts an event's payload needs.
//! Checking and evaluating a rule is `cyex_tv_shared::campaign_rules`; this stores them.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct RuleRow {
    pub id: String,
    pub name: String,
    pub event: String,
    /// The normalised rule.
    pub doc: Value,
    pub enabled: bool,
    pub gives_campaign: Option<Uuid>,
    pub gives_trigger: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Accounts it fired for.
    pub fired: i64,
    pub last_fired_at: Option<DateTime<Utc>>,
}

const RULE: &str = "r.id, r.name, r.event, r.doc, r.enabled, r.gives_campaign, r.gives_trigger,
    r.created_by, r.created_at, r.updated_at,
    (SELECT count(*) FROM campaign_rule_fires f WHERE f.rule_id = r.id) AS fired,
    (SELECT max(f.last_fired_at) FROM campaign_rule_fires f WHERE f.rule_id = r.id) AS last_fired_at";

/// What a rule is to be.
#[derive(Clone, Debug)]
pub struct RuleFields<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub event: &'a str,
    pub doc: &'a Value,
    pub enabled: bool,
    pub gives_campaign: Option<Uuid>,
    pub gives_trigger: Option<&'a str>,
}

/// Every rule, oldest first.
pub async fn list(conn: &mut PgConnection) -> DbResult<Vec<RuleRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RULE} FROM campaign_rules r ORDER BY r.created_at, r.id"
    ))
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: &str) -> DbResult<Option<RuleRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RULE} FROM campaign_rules r WHERE r.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Makes a rule, or replaces the one with its id (its fires stay). True when it was made.
pub async fn put(conn: &mut PgConnection, fields: &RuleFields<'_>, by: Uuid) -> DbResult<bool> {
    let made: bool = sqlx::query_scalar(
        "INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_campaign, gives_trigger,
                                     created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (id) DO UPDATE
            SET name = EXCLUDED.name, event = EXCLUDED.event, doc = EXCLUDED.doc,
                enabled = EXCLUDED.enabled, gives_campaign = EXCLUDED.gives_campaign,
                gives_trigger = EXCLUDED.gives_trigger, updated_at = now()
         RETURNING (xmax = 0)",
    )
    .bind(fields.id)
    .bind(fields.name)
    .bind(fields.event)
    .bind(fields.doc)
    .bind(fields.enabled)
    .bind(fields.gives_campaign)
    .bind(fields.gives_trigger)
    .bind(by)
    .fetch_one(conn)
    .await?;
    Ok(made)
}

/// Switches a rule on or off (in its document too). False when it doesn't exist.
pub async fn set_enabled(conn: &mut PgConnection, id: &str, enabled: bool) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE campaign_rules
            SET enabled = $2, doc = jsonb_set(doc, '{enabled}', to_jsonb($2)), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(enabled)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Removes a rule and its fires. False when it doesn't exist.
pub async fn delete(conn: &mut PgConnection, id: &str) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM campaign_rules WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// The switched-on rules listening to `event`: (id, document).
pub async fn listening(conn: &mut PgConnection, event: &str) -> DbResult<Vec<(String, Value)>> {
    Ok(sqlx::query_as(
        "SELECT id, doc FROM campaign_rules WHERE enabled AND event = $1 ORDER BY id",
    )
    .bind(event)
    .fetch_all(conn)
    .await?)
}

/// Records that `rule` fired for `account`. Once per account: only the first fire is kept (false
/// after it); otherwise every fire is counted.
pub async fn fire(
    conn: &mut PgConnection,
    rule: &str,
    account: Uuid,
    once_per_account: bool,
) -> DbResult<bool> {
    let sql = if once_per_account {
        "INSERT INTO campaign_rule_fires (rule_id, account_id) VALUES ($1, $2)
         ON CONFLICT DO NOTHING"
    } else {
        "INSERT INTO campaign_rule_fires (rule_id, account_id) VALUES ($1, $2)
         ON CONFLICT (rule_id, account_id) DO UPDATE
            SET last_fired_at = now(), fired_count = campaign_rule_fires.fired_count + 1"
    };
    let done = sqlx::query(sql)
        .bind(rule)
        .bind(account)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Records that `rule` fired for `account` with `key` (the platform of `account.linked`, ADR
/// 0086). Each key once: true the first time.
pub async fn fire_key(
    conn: &mut PgConnection,
    rule: &str,
    account: Uuid,
    key: &str,
) -> DbResult<bool> {
    let done = sqlx::query(
        "INSERT INTO campaign_rule_fire_keys (rule_id, account_id, fire_key) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(rule)
    .bind(account)
    .bind(key)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The keys rules opening campaign `campaign` (by its id, or its `trigger`) fired with for the
/// account, first fired first, each once.
pub async fn fired_keys(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    trigger: &str,
) -> DbResult<Vec<String>> {
    let rows: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT k.fire_key, min(k.fired_at) AS first
           FROM campaign_rule_fire_keys k
           JOIN campaign_rules r ON r.id = k.rule_id
          WHERE k.account_id = $1 AND (r.gives_campaign = $2 OR r.gives_trigger = $3)
          GROUP BY k.fire_key
          ORDER BY first, k.fire_key",
    )
    .bind(account)
    .bind(campaign)
    .bind(trigger)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(k, _)| k).collect())
}

/// How often `rule` fired for `account` (0: never).
pub async fn fired_count(conn: &mut PgConnection, rule: &str, account: Uuid) -> DbResult<i32> {
    Ok(sqlx::query_scalar(
        "SELECT fired_count FROM campaign_rule_fires WHERE rule_id = $1 AND account_id = $2",
    )
    .bind(rule)
    .bind(account)
    .fetch_optional(conn)
    .await?
    .unwrap_or(0))
}

/// The trigger whose old condition still opens its campaigns next to the rules' fires: the
/// account imported at least one emote of its own (ADR 0060). It covers imports that no rule saw
/// (an API without rules during a rolling deploy, a backfill that was lost).
pub(crate) const LEGACY_IMPORT: &str = "emote_import";

/// Whether a rule opening campaign `campaign` (by its id, or by its `trigger`) fired for the
/// account. Fires count whether the rule is on now or not. A campaign with the trigger
/// `emote_import` also opens for any account that imported an emote, as before the rules.
pub async fn opens(
    conn: &mut PgConnection,
    account: Uuid,
    campaign: Uuid,
    trigger: &str,
) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campaign_rule_fires f
                          JOIN campaign_rules r ON r.id = f.rule_id
                         WHERE f.account_id = $1
                           AND (r.gives_campaign = $2 OR r.gives_trigger = $3))
             OR ($3 = $4 AND EXISTS (SELECT 1 FROM emote_imports i
                                       JOIN emote_import_items it ON it.import_id = i.id
                                      WHERE i.account_id = $1 AND it.outcome = 'imported'))",
    )
    .bind(account)
    .bind(campaign)
    .bind(trigger)
    .bind(LEGACY_IMPORT)
    .fetch_one(conn)
    .await?)
}

/// Per campaign: the accounts it is open to (its rules fired for them, or, for `emote_import`
/// campaigns, they imported an emote), each counted once.
pub async fn opened_counts(conn: &mut PgConnection) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "WITH opened AS (
             SELECT c.id AS campaign_id, f.account_id
               FROM campaigns c
               JOIN campaign_rules r ON r.gives_campaign = c.id OR r.gives_trigger = c.trigger
               JOIN campaign_rule_fires f ON f.rule_id = r.id
             UNION
             SELECT c.id, i.account_id
               FROM campaigns c
               JOIN emote_imports i ON c.trigger = $1
               JOIN emote_import_items it ON it.import_id = i.id AND it.outcome = 'imported'
         )
         SELECT campaign_id, count(*) FROM opened GROUP BY campaign_id",
    )
    .bind(LEGACY_IMPORT)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Which of `ids` name a campaign.
pub async fn campaign_exists(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM campaigns WHERE id = $1)")
            .bind(id)
            .fetch_one(conn)
            .await?,
    )
}

// What event payloads need

/// Whole days since the account was made.
pub async fn account_age_days(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(floor(extract(epoch FROM now() - created_at) / 86400)::bigint, 0)
           FROM accounts WHERE id = $1",
    )
    .bind(account)
    .fetch_optional(conn)
    .await?
    .unwrap_or(0))
}

/// Marks the first app sign-in from cyex deck of the account behind app session `session`.
/// Returns the account the first time (and only then), `None` for every later sign-in or when
/// the session isn't a `client` one.
pub async fn claim_deck_first_sign_in(
    conn: &mut PgConnection,
    session: Uuid,
    client: &str,
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE accounts SET deck_first_sign_in_at = now()
          WHERE deck_first_sign_in_at IS NULL
            AND id = (SELECT account_id FROM sessions WHERE id = $1 AND app_client_id = $2)
          RETURNING id",
    )
    .bind(session)
    .bind(client)
    .fetch_optional(conn)
    .await?)
}

/// The account's imported emotes (every import), and those of import `import`. One of the
/// provider's emotes counts once, however often it was imported.
pub async fn imported_counts(
    conn: &mut PgConnection,
    account: Uuid,
    import: Uuid,
) -> DbResult<(i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT count(DISTINCT (i.provider, it.external_id)),
                count(DISTINCT (i.provider, it.external_id)) FILTER (WHERE i.id = $2)
           FROM emote_imports i
           JOIN emote_import_items it ON it.import_id = i.id
          WHERE i.account_id = $1 AND it.outcome = 'imported'",
    )
    .bind(account)
    .bind(import)
    .fetch_one(conn)
    .await?)
}

/// Emotes ever uploaded to the account, deleted ones included: not imported ones, nor those staff
/// moved to it.
pub async fn uploads_total(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM emotes e
          WHERE e.owner_account_id = $1 AND e.transferred_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM imported_emotes i WHERE i.emote_id = e.id)",
    )
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// What the identity ledger (ADR 0082) knows about `account`'s login on `platform`, just linked:
/// whether this is that login's first link ever, on any account, and how many of the account's
/// logins were first connected to another account.
pub async fn link_history(
    conn: &mut PgConnection,
    account: Uuid,
    platform: &str,
) -> DbResult<(bool, i64)> {
    Ok(sqlx::query_as(
        "SELECT coalesce(bool_or(i.platform = $2 AND l.links = 1), false),
                count(*) FILTER (WHERE l.first_account <> $1)
           FROM identities i
           JOIN identity_ledger l ON l.key = identity_ledger_key(i.platform, i.platform_user_id)
          WHERE i.account_id = $1",
    )
    .bind(account)
    .bind(platform)
    .fetch_one(conn)
    .await?)
}

/// The platform identities the account has.
pub async fn identities_total(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM identities WHERE account_id = $1")
            .bind(account)
            .fetch_one(conn)
            .await?,
    )
}
