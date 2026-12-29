//! Campaign trigger rules (ADR 0060): staff import JSON rules that say which event, under which
//! conditions, opens which campaign, and the events fire them where they happen.
//!
//! - Staff (`campaigns.manage`) list, import (create or replace by id), check (a dry run), switch
//!   and delete rules, and read the event catalog. Every change is audited.
//! - Each event hook ([`emotes_imported`], [`emotes_uploaded`], [`after_sign_in`], [`after_app_sign_in`]) runs in the
//!   event's own transaction: it loads the event's rules that are on and inside their window,
//!   builds the payload only when there is one, and records a fire for each rule whose
//!   conditions hold (once per account, or counted). The emote hooks run in a savepoint: a rule
//!   that fails is logged and rolled back, and the import or upload carries on.
//! - A campaign's eligibility reads those fires (`cyex_tv_db::campaigns::triggered`).

use crate::campaigns::{DELETE, EDIT, SEE};
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::campaign_rules::{self as db, RuleFields, RuleRow};
use cyex_tv_db::ids;
use cyex_tv_shared::campaign_rules::{
    self as rules, CampaignRule, CampaignRuleCatalog, CampaignRuleCheck, Gives, Payload, Rule,
    RuleProblem,
};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::CampaignTrigger;
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, require_any};
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::shop::staff_rate_limited;
use crate::state::AppState;
use crate::views::time;

// Events

/// The rules listening to `event` that take events now, read from their stored documents. A
/// document that no longer reads (a field the catalog dropped) is skipped with a warning.
async fn listening(conn: &mut PgConnection, event: &str) -> ApiResult<Vec<(String, Rule)>> {
    let now = Utc::now();
    let stored = db::listening(conn, event).await.map_err(db_error)?;
    Ok(stored
        .into_iter()
        .filter_map(|(id, doc)| match rules::check(&doc) {
            Ok(rule) => rule.live_at(now).then_some((id, rule)),
            Err(problems) => {
                tracing::warn!(rule = %id, problems = %rules::summary(&problems), "a stored campaign rule doesn't read; skipped");
                None
            }
        })
        .collect())
}

/// Records a fire for each rule whose conditions hold, and the event's `key` with it (the
/// platform of `account.linked`; ADR 0086: each key once, whether or not the rule fires once
/// per account, so a campaign claimed per platform opens again for a new one). Returns the ids
/// of the rules that fired anew.
async fn fire(
    conn: &mut PgConnection,
    account: Uuid,
    listening: &[(String, Rule)],
    payload: &Payload,
    key: Option<&str>,
) -> ApiResult<Vec<String>> {
    let mut fired = Vec::new();
    for (id, rule) in listening {
        if !rule.matches(payload) {
            continue;
        }
        let new = db::fire(conn, id, account, rule.once_per_account)
            .await
            .map_err(db_error)?;
        let new_key = match key.filter(|k| !k.is_empty()) {
            Some(k) => db::fire_key(conn, id, account, k).await.map_err(db_error)?,
            None => false,
        };
        if new || new_key {
            fired.push(id.clone());
        }
    }
    if !fired.is_empty() {
        tracing::info!(account = %ids::to_text(account), rules = ?fired, "campaign rules fired");
        // A campaign a rule opened gives its days at once (ADR 0081).
        crate::campaigns::give_open(conn, account).await?;
    }
    Ok(fired)
}

async fn age(conn: &mut PgConnection, account: Uuid) -> ApiResult<i64> {
    db::account_age_days(conn, account).await.map_err(db_error)
}

/// Rules on `emotes.imported`, in `conn` as it is.
async fn on_imported(
    conn: &mut PgConnection,
    account: Uuid,
    import: Uuid,
    provider: &str,
    animated: bool,
) -> ApiResult<Vec<String>> {
    let listening = listening(conn, rules::EMOTES_IMPORTED).await?;
    if listening.is_empty() {
        return Ok(Vec::new());
    }
    let (total, this_run) = db::imported_counts(conn, account, import)
        .await
        .map_err(db_error)?;
    let payload = Payload::new()
        .text("provider", provider)
        .int("imported_total", total)
        .int("imported_this_run", this_run)
        .bool("animated", animated)
        .int("account_age_days", age(conn, account).await?);
    fire(conn, account, &listening, &payload, None).await
}

/// Rules on `emotes.uploaded`, in `conn` as it is.
async fn on_uploaded(
    conn: &mut PgConnection,
    owner: Uuid,
    animated: bool,
    by_editor: bool,
) -> ApiResult<Vec<String>> {
    let listening = listening(conn, rules::EMOTES_UPLOADED).await?;
    if listening.is_empty() {
        return Ok(Vec::new());
    }
    let payload = Payload::new()
        .int(
            "uploads_total",
            db::uploads_total(conn, owner).await.map_err(db_error)?,
        )
        .bool("animated", animated)
        .bool("by_editor", by_editor)
        .int("account_age_days", age(conn, owner).await?);
    fire(conn, owner, &listening, &payload, None).await
}

/// `account.created`: a first sign-in on `platform` made the account.
async fn account_created(
    conn: &mut PgConnection,
    account: Uuid,
    platform: &str,
) -> ApiResult<Vec<String>> {
    let listening = listening(conn, rules::ACCOUNT_CREATED).await?;
    if listening.is_empty() {
        return Ok(Vec::new());
    }
    let payload = Payload::new().text("platform", platform);
    fire(conn, account, &listening, &payload, None).await
}

/// `account.linked`: an identity on `platform` was linked to the account.
async fn account_linked(
    conn: &mut PgConnection,
    account: Uuid,
    platform: &str,
) -> ApiResult<Vec<String>> {
    let listening = listening(conn, rules::ACCOUNT_LINKED).await?;
    if listening.is_empty() {
        return Ok(Vec::new());
    }
    let (first_link, moved) = db::link_history(conn, account, platform)
        .await
        .map_err(db_error)?;
    let payload = Payload::new()
        .text("platform", platform)
        .int(
            "identities_total",
            db::identities_total(conn, account)
                .await
                .map_err(db_error)?,
        )
        .bool("first_link", first_link)
        .int("moved_identities", moved)
        .int("account_age_days", age(conn, account).await?);
    fire(conn, account, &listening, &payload, Some(platform)).await
}

/// `app.deck_signed_in`: the app session `session` of `client` was just made. Fires the rules
/// only the first time the account signs in from cyex deck. A failure is logged, never shown:
/// the app is signed in. The event is not replayed (ADR 0060).
pub async fn after_app_sign_in(state: &AppState, session: Uuid, client: &str) {
    if client != cyex_tv_auth::app::DECK.id {
        return;
    }
    let run = async {
        let mut conn = errors::conn(state).await?;
        let mut tx = conn.begin().await.map_err(sqlx_error)?;
        let first = db::claim_deck_first_sign_in(&mut tx, session, client)
            .await
            .map_err(db_error)?;
        if let Some(account) = first {
            let listening = listening(&mut tx, rules::DECK_SIGNED_IN).await?;
            if !listening.is_empty() {
                let payload = Payload::new().int("account_age_days", age(&mut tx, account).await?);
                fire(&mut tx, account, &listening, &payload, None).await?;
            }
        }
        tx.commit().await.map_err(sqlx_error)
    };
    if let Err(err) = run.await {
        tracing::warn!(
            code = err.code,
            "campaign rules after an app sign-in failed"
        );
    }
}

/// What an event hook that must not fail its event returns: the rules that fired, or none when
/// they failed (logged; their savepoint is rolled back).
fn kept_going(event: &str, account: Uuid, result: ApiResult<Vec<String>>) -> Vec<String> {
    result.unwrap_or_else(|err| {
        tracing::warn!(
            event,
            account = %ids::to_text(account),
            code = err.code,
            message = %err.message,
            "campaign rules failed; the event carries on without them"
        );
        Vec::new()
    })
}

/// `emotes.imported`: one emote of the account's import `import` came in from `provider`. Runs
/// in a savepoint of that emote's transaction, after its import item is recorded, so the emote
/// and its fires commit together; a failing rule never fails the import. Returns the rules that
/// fired.
pub async fn emotes_imported(
    conn: &mut PgConnection,
    account: Uuid,
    import: Uuid,
    provider: &str,
    animated: bool,
) -> Vec<String> {
    let run = async {
        let mut sp = conn.begin().await.map_err(sqlx_error)?;
        let fired = on_imported(&mut sp, account, import, provider, animated).await?;
        sp.commit().await.map_err(sqlx_error)?;
        Ok(fired)
    };
    kept_going(rules::EMOTES_IMPORTED, account, run.await)
}

/// `emotes.uploaded`: an emote was uploaded to `owner` (by an editor when `by_editor`). Runs in a
/// savepoint of the upload's transaction; a failing rule never fails the upload. Returns the
/// rules that fired.
pub async fn emotes_uploaded(
    conn: &mut PgConnection,
    owner: Uuid,
    animated: bool,
    by_editor: bool,
) -> Vec<String> {
    let run = async {
        let mut sp = conn.begin().await.map_err(sqlx_error)?;
        let fired = on_uploaded(&mut sp, owner, animated, by_editor).await?;
        sp.commit().await.map_err(sqlx_error)?;
        Ok(fired)
    };
    kept_going(rules::EMOTES_UPLOADED, owner, run.await)
}

/// After a sign-in (the callback): fires `account.created` or `account.linked` in a short
/// transaction of its own. A failure is logged, never shown: the person is signed in. The event
/// is not replayed (ADR 0060).
pub async fn after_sign_in(
    state: &AppState,
    account: Uuid,
    platform: &str,
    created: bool,
    linked: bool,
) {
    if !created && !linked {
        return;
    }
    let run = async {
        let mut conn = errors::conn(state).await?;
        let mut tx = conn.begin().await.map_err(sqlx_error)?;
        if created {
            account_created(&mut tx, account, platform).await?;
        } else {
            account_linked(&mut tx, account, platform).await?;
        }
        tx.commit().await.map_err(sqlx_error)
    };
    if let Err(err) = run.await {
        tracing::warn!(code = err.code, "campaign rules after a sign-in failed");
    }
}

// Staff

fn bad_rule(problems: &[RuleProblem]) -> ApiError {
    bad("bad_rule", rules::summary(problems))
}

fn view(row: &RuleRow) -> CampaignRule {
    let text = |key: &str| row.doc.get(key).and_then(Value::as_str).map(str::to_owned);
    CampaignRule {
        id: row.id.clone(),
        name: row.name.clone(),
        event: row.event.clone(),
        enabled: row.enabled,
        once_per_account: row
            .doc
            .get("once_per_account")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        starts_at: text("starts_at"),
        ends_at: text("ends_at"),
        gives_campaign_id: row.gives_campaign.map(ids::to_text),
        gives_trigger: row
            .gives_trigger
            .as_deref()
            .and_then(CampaignTrigger::parse),
        json: rules::pretty(&row.doc),
        fired: u32::try_from(row.fired).unwrap_or(u32::MAX),
        last_fired_at: row.last_fired_at.map(time),
        created_at: time(row.created_at),
        updated_at: time(row.updated_at),
    }
}

async fn staff(
    state: &AppState,
    caller: &Caller,
    any: &[&str],
) -> ApiResult<sqlx::pool::PoolConnection<sqlx::Postgres>> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, any).await?;
    Ok(conn)
}

/// Every rule, oldest first, with how many accounts it fired for. Needs `campaigns.manage`.
pub async fn list(state: &AppState, caller: &Caller) -> ApiResult<Vec<CampaignRule>> {
    let mut conn = staff(state, caller, SEE).await?;
    let rows = db::list(&mut conn).await.map_err(db_error)?;
    Ok(rows.iter().map(view).collect())
}

/// The events rules can listen to, their payload fields and operators, and a template each.
/// Needs `campaigns.manage`.
pub async fn catalog(state: &AppState, caller: &Caller) -> ApiResult<CampaignRuleCatalog> {
    staff(state, caller, SEE).await?;
    Ok(rules::catalog())
}

/// The campaign a rule names, as a row ID. A text that isn't an ID is a problem of the rule.
fn campaign_id(rule: &Rule) -> Result<Option<Uuid>, Vec<RuleProblem>> {
    match &rule.gives {
        Gives::Campaign(text) => ids::from_text(text).map(Some).ok_or_else(|| {
            vec![RuleProblem {
                path: "gives.campaign".into(),
                message: "No campaign has this id. Copy it from the campaign's row.".into(),
            }]
        }),
        Gives::CampaignsWithTrigger(_) => Ok(None),
    }
}

/// What a rule gives, as stored: (campaign, trigger).
fn gives_of(rule: &Rule, campaign: Option<Uuid>) -> (Option<Uuid>, Option<&'static str>) {
    match &rule.gives {
        Gives::Campaign(_) => (campaign, None),
        Gives::CampaignsWithTrigger(t) => (None, Some(t.as_str())),
    }
}

/// A rule that has fired keeps its event and what it gives (ADR 0060): who it fired for got
/// that reward for that event. The problems a replacement changing either would have.
fn fixed_changes(old: &RuleRow, rule: &Rule, campaign: Option<Uuid>) -> Vec<RuleProblem> {
    let mut out = Vec::new();
    if old.fired == 0 {
        return out;
    }
    if old.event != rule.event.name {
        out.push(RuleProblem {
            path: "event".into(),
            message: format!(
                "This rule has already fired, so its event stays \"{}\". Make a new rule for a different reward.",
                old.event
            ),
        });
    }
    let (gives_campaign, gives_trigger) = gives_of(rule, campaign);
    if old.gives_campaign != gives_campaign || old.gives_trigger.as_deref() != gives_trigger {
        out.push(RuleProblem {
            path: "gives".into(),
            message: "This rule has already fired, so what it gives stays. Make a new rule for a different reward.".into(),
        });
    }
    out
}

/// What staff should know before importing a rule that reads: what it replaces, and a campaign
/// that doesn't exist.
async fn notes(
    conn: &mut PgConnection,
    rule: &Rule,
    campaign: Option<Uuid>,
) -> ApiResult<Vec<String>> {
    let mut out = Vec::new();
    if let Some(id) = &rule.id
        && let Some(old) = db::get(conn, id).await.map_err(db_error)?
    {
        out.push(format!(
            "Replaces the rule \"{}\" (id {id}); the {} accounts it fired for keep their fires.",
            old.name, old.fired
        ));
        if old.fired > 0 {
            out.push(
                "It has fired, so its event and what it gives stay; make a new rule for a different reward."
                    .into(),
            );
        }
    }
    if let Some(campaign) = campaign
        && !db::campaign_exists(conn, campaign)
            .await
            .map_err(db_error)?
    {
        out.push("No campaign has this id yet: the rule gives nothing until one does.".into());
    }
    if !rule.enabled {
        out.push("The rule is off (\"enabled\": false): it fires once switched on.".into());
    }
    Ok(out)
}

/// A dry run: the rule's problems with their paths, or its normalised form and notes. Needs
/// `campaigns.manage`.
pub async fn validate(
    state: &AppState,
    caller: &Caller,
    json: &str,
) -> ApiResult<CampaignRuleCheck> {
    let mut conn = staff(state, caller, EDIT).await?;
    let mut checked = rules::parse(json).and_then(|rule| campaign_id(&rule).map(|c| (rule, c)));
    if let Ok((rule, campaign)) = &checked
        && let Some(id) = &rule.id
        && let Some(old) = db::get(&mut conn, id).await.map_err(db_error)?
    {
        let problems = fixed_changes(&old, rule, *campaign);
        if !problems.is_empty() {
            checked = Err(problems);
        }
    }
    Ok(match checked {
        Err(problems) => CampaignRuleCheck {
            ok: false,
            problems,
            json: None,
            notes: Vec::new(),
        },
        Ok((rule, campaign)) => CampaignRuleCheck {
            ok: true,
            problems: Vec::new(),
            json: Some(rules::pretty(&rule.to_json())),
            notes: notes(&mut conn, &rule, campaign).await?,
        },
    })
}

/// Imports a rule: makes it, or replaces the rule with its id (whose fires stay). Without an
/// id one is made. `bad_rule` lists every problem; `rule_in_use` when a rule that has fired
/// would change its event or what it gives. Needs `campaigns.manage`, and `subscriptions.grant`
/// for one that is on and opens a campaign giving days. Audited.
pub async fn import(state: &AppState, caller: &Caller, json: &str) -> ApiResult<CampaignRule> {
    let mut conn = staff(state, caller, EDIT).await?;
    let mut rule = rules::parse(json).map_err(|p| bad_rule(&p))?;
    let campaign = campaign_id(&rule).map_err(|p| bad_rule(&p))?;
    let id = rule
        .id
        .clone()
        .unwrap_or_else(|| ids::to_text(ids::new_id()).to_ascii_lowercase());
    rule.id = Some(id.clone());
    let doc = rule.to_json();
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::get(&mut tx, &id).await.map_err(db_error)?;
    if let Some(old) = &before {
        let problems = fixed_changes(old, &rule, campaign);
        if !problems.is_empty() {
            return Err(bad("rule_in_use", rules::summary(&problems)));
        }
    }
    let (_, gives_trigger) = gives_of(&rule, campaign);
    if rule.enabled {
        crate::campaigns::may_open(&mut tx, caller, campaign, gives_trigger).await?;
    }
    let made = db::put(
        &mut tx,
        &RuleFields {
            id: &id,
            name: &rule.name,
            event: rule.event.name,
            doc: &doc,
            enabled: rule.enabled,
            gives_campaign: campaign,
            gives_trigger,
        },
        caller.account_id,
    )
    .await
    .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            if made {
                "campaign_rule.created"
            } else {
                "campaign_rule.updated"
            },
            "campaign_rule",
            &id,
        )
        .change(before.map(|b| b.doc), Some(doc)),
    )
    .await?;
    let row = db::get(&mut tx, &id)
        .await
        .map_err(db_error)?
        .ok_or_else(ApiError::internal)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&row))
}

/// Switches a rule on or off. Needs `campaigns.manage`, and `subscriptions.grant` to switch on one
/// that opens a campaign giving days. Audited.
pub async fn set_enabled(
    state: &AppState,
    caller: &Caller,
    id: &str,
    enabled: bool,
) -> ApiResult<CampaignRule> {
    let mut conn = staff(state, caller, EDIT).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if before.enabled == enabled {
        return Ok(view(&before));
    }
    if enabled {
        let trigger = before.gives_trigger.as_deref();
        crate::campaigns::may_open(&mut tx, caller, before.gives_campaign, trigger).await?;
    }
    db::set_enabled(&mut tx, id, enabled)
        .await
        .map_err(db_error)?;
    let row = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            if enabled {
                "campaign_rule.enabled"
            } else {
                "campaign_rule.disabled"
            },
            "campaign_rule",
            id,
        )
        .change(Some(before.doc), Some(row.doc.clone())),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&row))
}

/// Deletes a rule that never fired. One that has is refused (`rule_in_use`): it gave rewards,
/// so it is switched off instead, and its fires keep the campaigns it opened. False when it
/// didn't exist. Needs `campaigns.manage`. Audited.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let mut conn = staff(state, caller, DELETE).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(before) = db::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    if before.fired > 0 {
        return Err(bad(
            "rule_in_use",
            "Turn it off instead; it has already given rewards.",
        ));
    }
    db::delete(&mut tx, id).await.map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("campaign_rule.deleted", "campaign_rule", id).change(
            Some(serde_json::json!({ "rule": before.doc, "fired": before.fired })),
            None,
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}
