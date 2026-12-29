//! Which accounts look like the same person's, and restrictions on an IP address (ADR 0097).
//!
//! - Addresses and browsers are noted at sign-in, and an address again while a website session is
//!   used (at most hourly). Never for apps and tokens: a bot's server isn't its user.
//! - `users.linked_accounts` reads an account's links and addresses; `users.restrict_ips` reads
//!   the addresses and restricts them. No other permission includes either.
//! - Staff never see the addresses or links of an owner or of someone at or above their own
//!   highest role, and can't restrict an address such an account uses, nor their own.
//! - Audit entries name the restriction, never the address.

use std::collections::{BTreeMap, HashMap};

use axum::http::StatusCode;
use axum::http::header::USER_AGENT;
use cyex_tv_auth::Caller;
use cyex_tv_db::sessions::SessionKind;
use cyex_tv_db::{accounts, ids, ip_restrictions, reads, seen};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, IpRestriction, IpRestrictionInput, IpRestrictionKind, LinkConfidence,
    LinkReason, LinkReasonKind, LinkedAccount, SeenAddress,
};
use cyex_tv_shared::permissions::{USERS_LINKED_ACCOUNTS, USERS_RESTRICT_IPS};
use cyex_tv_shared::ratelimit::public_network;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::admin::{actor, rule};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{Audit, bad, record_audit, sqlx_error};
use crate::limits::ClientIp;
use crate::state::AppState;
use crate::views;

/// How often an account's address is written while it is used.
pub const NOTE_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);
/// Addresses and linked accounts listed at most.
const LISTED: usize = 100;
/// Running restrictions listed at most.
const RUNNING: i64 = 500;
/// With more accounts than this on one address, sharing it says little: a school, a café, a
/// mobile network.
const BUSY: i64 = 5;

/// The signed-in caller as staff restrictions on their address leave them, noting where the
/// account is used from. `None` while the address may not be used signed in.
pub async fn admit(
    state: &AppState,
    caller: Option<Caller>,
    ip: Option<&ClientIp>,
    headers: &axum::http::HeaderMap,
) -> ApiResult<Option<Caller>> {
    let Some(mut caller) = caller else {
        return Ok(None);
    };
    let Some(address) = ip.and_then(|ip| public_network(&ip.0)) else {
        return Ok(Some(caller));
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if !caller.owner {
        let holds = ip_restrictions::holds(&mut conn, &address)
            .await
            .map_err(db_error)?;
        if holds.sign_in {
            return Ok(None);
        }
        caller.uploads_stopped = holds.uploads;
    }
    if caller.kind == SessionKind::Site {
        let key = format!("{} {address}", caller.account_id);
        if state.seen.get(&key).is_none() {
            state.seen.put(key, ());
            let agent = headers.get(USER_AGENT).and_then(|v| v.to_str().ok());
            if let Err(err) = seen::note(
                &mut conn,
                caller.account_id,
                seen::Kind::Ip,
                &address,
                agent,
            )
            .await
            {
                tracing::warn!(error = %err, "noting an account's address failed");
            }
        }
    }
    Ok(Some(caller))
}

/// `403 ip_restricted` when staff stopped uploads from the caller's address.
pub fn may_upload(caller: &Caller) -> ApiResult<()> {
    if caller.uploads_stopped {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "ip_restricted",
            "Uploads from your network are restricted. If that's a mistake, email abuse@cyex.tv.",
        ));
    }
    Ok(())
}

async fn ranks(
    state: &AppState,
    conn: &mut PgConnection,
    accounts: &[Uuid],
) -> ApiResult<Vec<seen::Rank>> {
    let owners = &state.auth.config().owners;
    seen::ranks(conn, accounts, &owners.identities, &owners.accounts)
        .await
        .map_err(db_error)
}

/// The account, when the caller may look at where it is used from. One whose deletion is pending
/// too: it can come back.
async fn visible(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Uuid> {
    let account_id = parse_id(account_id)?;
    accounts::get(conn, account_id)
        .await
        .map_err(db_error)?
        .filter(|a| !a.erased())
        .ok_or_else(not_found)?;
    if account_id != caller.account_id && !caller.owner {
        let me = actor(conn, caller).await?;
        for rank in ranks(state, conn, &[account_id]).await? {
            if rank.owner {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "owner_protected",
                    "Only an owner can see this for an owner's account.",
                ));
            }
            me.may_act_on(rank.highest).map_err(rule)?;
        }
    }
    Ok(account_id)
}

fn kind_view(raw: &str) -> Option<IpRestrictionKind> {
    Some(match ip_restrictions::Kind::parse(raw)? {
        ip_restrictions::Kind::NewAccounts => IpRestrictionKind::NewAccounts,
        ip_restrictions::Kind::Uploads => IpRestrictionKind::Uploads,
        ip_restrictions::Kind::SignIn => IpRestrictionKind::SignIn,
    })
}

fn restriction_view(r: &ip_restrictions::IpRestriction) -> Option<IpRestriction> {
    Some(IpRestriction {
        id: ids::to_text(r.id),
        address: r.network.clone(),
        kind: kind_view(&r.kind)?,
        reason: r.reason.clone(),
        ends_at: r.ends_at.map(views::time),
        created_at: views::time(r.created_at),
        created_by: r.created_by.map(ids::to_text),
    })
}

/// The addresses an account was used from in the last 90 days, the latest first.
pub async fn addresses(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<SeenAddress>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(
        &mut conn,
        caller,
        &[USERS_LINKED_ACCOUNTS, USERS_RESTRICT_IPS],
    )
    .await?;
    let account_id = visible(state, &mut conn, caller, account_id).await?;
    let rows = seen::addresses(&mut conn, account_id, LISTED as i64)
        .await
        .map_err(db_error)?;
    let networks: Vec<String> = rows.iter().map(|r| r.address.clone()).collect();
    let mut held: HashMap<String, Vec<IpRestriction>> = HashMap::new();
    for r in ip_restrictions::running_at(&mut conn, &networks)
        .await
        .map_err(db_error)?
    {
        if let Some(view) = restriction_view(&r) {
            held.entry(r.network).or_default().push(view);
        }
    }
    Ok(rows
        .into_iter()
        .map(|r| SeenAddress {
            restrictions: held.remove(&r.address).unwrap_or_default(),
            address: r.address,
            first_seen_at: views::time(r.first_seen_at),
            last_seen_at: views::time(r.last_seen_at),
            accounts: i32::try_from(r.accounts).unwrap_or(i32::MAX),
        })
        .collect())
}

/// How much one shared thing says: a browser or a login that moved is strong; an address is
/// likely with the same browser version on a quiet address, else only possible.
fn confidence(s: &seen::Shared) -> LinkConfidence {
    match s.kind.as_str() {
        "ip" if s.same_device && s.accounts <= BUSY => LinkConfidence::Likely,
        "ip" => LinkConfidence::Possible,
        _ => LinkConfidence::Strong,
    }
}

fn weight(c: LinkConfidence) -> u8 {
    match c {
        LinkConfidence::Strong => 2,
        LinkConfidence::Likely => 1,
        LinkConfidence::Possible => 0,
    }
}

fn reason_view(s: &seen::Shared) -> LinkReason {
    LinkReason {
        kind: match s.kind.as_str() {
            "browser" => LinkReasonKind::Browser,
            "login" => LinkReasonKind::Login,
            _ => LinkReasonKind::Address,
        },
        address: s.address.clone(),
        same_device: s.same_device,
        accounts: s
            .address
            .is_some()
            .then(|| i32::try_from(s.accounts).unwrap_or(i32::MAX)),
        last_seen_at: views::time(s.last_seen_at),
    }
}

/// The accounts that look like the same person's, the surest first. Accounts the caller may not
/// look into (an owner's, or one at or above their own highest role) are left out.
pub async fn linked(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<LinkedAccount>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[USERS_LINKED_ACCOUNTS]).await?;
    let account_id = visible(state, &mut conn, caller, account_id).await?;
    let mut by: BTreeMap<Uuid, Vec<seen::Shared>> = BTreeMap::new();
    for s in seen::shared(&mut conn, account_id)
        .await
        .map_err(db_error)?
    {
        by.entry(s.account_id).or_default().push(s);
    }
    if !caller.owner {
        let me = actor(&mut conn, caller).await?;
        let all: Vec<Uuid> = by.keys().copied().collect();
        for rank in ranks(state, &mut conn, &all).await? {
            let own = rank.account_id == caller.account_id;
            if !own && (rank.owner || me.may_act_on(rank.highest).is_err()) {
                by.remove(&rank.account_id);
            }
        }
    }
    let mut links: Vec<(
        LinkConfidence,
        chrono::DateTime<chrono::Utc>,
        Uuid,
        Vec<seen::Shared>,
    )> = by
        .into_iter()
        .filter_map(|(id, mut shared)| {
            shared.sort_by_key(|s| {
                (
                    std::cmp::Reverse(weight(confidence(s))),
                    std::cmp::Reverse(s.last_seen_at),
                )
            });
            let best = shared.iter().map(confidence).max_by_key(|c| weight(*c))?;
            let last = shared.iter().map(|s| s.last_seen_at).max()?;
            Some((best, last, id, shared))
        })
        .collect();
    links.sort_by_key(|(c, last, id, _)| {
        (std::cmp::Reverse(weight(*c)), std::cmp::Reverse(*last), *id)
    });
    links.truncate(LISTED);
    let shown: Vec<Uuid> = links.iter().map(|l| l.2).collect();
    let names = reads::summaries(&mut conn, &shown)
        .await
        .map_err(db_error)?;
    let mut out = Vec::with_capacity(links.len());
    for (confidence, _, id, shared) in links {
        let Some(account) = accounts::get(&mut conn, id).await.map_err(db_error)? else {
            continue;
        };
        out.push(LinkedAccount {
            account: names
                .get(&id)
                .map(AccountSummary::from)
                .unwrap_or_else(|| AccountSummary {
                    id: ids::to_text(id),
                    display_name: String::new(),
                    avatar: None,
                    avatar_custom: None,
                    avatar_platform: None,
                }),
            confidence,
            reasons: shared.iter().take(5).map(reason_view).collect(),
            created_at: views::time(account.created_at),
            blocked: account.blocked_at.is_some(),
            uploads_blocked: account.restricted_at.is_some(),
            deleted: account.deleted_at.is_some(),
        });
    }
    Ok(out)
}

/// Every running restriction on an address, the newest first.
pub async fn running(state: &AppState, caller: &Caller) -> ApiResult<Vec<IpRestriction>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[USERS_RESTRICT_IPS]).await?;
    Ok(ip_restrictions::running(&mut conn, RUNNING)
        .await
        .map_err(db_error)?
        .iter()
        .filter_map(restriction_view)
        .collect())
}

fn audited(r: &ip_restrictions::IpRestriction) -> Value {
    json!({ "kind": r.kind, "reason": r.reason, "until": r.ends_at.map(views::time) })
}

/// Restricts an address, replacing a running restriction of the same kind.
pub async fn place(
    state: &AppState,
    caller: &Caller,
    from: &str,
    input: &IpRestrictionInput,
) -> ApiResult<IpRestriction> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[USERS_RESTRICT_IPS]).await?;
    let address = public_network(&input.address).ok_or_else(|| {
        bad(
            "bad_address",
            "Enter one public IP address, like 203.0.113.7 or 2001:db8:1:2::/64.",
        )
    })?;
    let reason = crate::abuse::text(&input.reason, "reason")?;
    let ends = crate::abuse::until(input.until.as_deref())?;
    if public_network(from).as_deref() == Some(address.as_str()) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_address",
            "That's the address you're using now.",
        ));
    }
    if !caller.owner {
        let me = actor(&mut tx, caller).await?;
        let owners = &state.auth.config().owners;
        for rank in seen::staff_at(&mut tx, &address, &owners.identities, &owners.accounts)
            .await
            .map_err(db_error)?
        {
            if rank.account_id != caller.account_id
                && (rank.owner || me.may_act_on(rank.highest).is_err())
            {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "staff_address",
                    "You can't restrict this address: someone at or above your role uses it.",
                ));
            }
        }
    }
    let kind = match input.kind {
        IpRestrictionKind::NewAccounts => ip_restrictions::Kind::NewAccounts,
        IpRestrictionKind::Uploads => ip_restrictions::Kind::Uploads,
        IpRestrictionKind::SignIn => ip_restrictions::Kind::SignIn,
    };
    let row = ip_restrictions::place(&mut tx, &address, kind, &reason, ends, caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "ip.restriction_placed",
            "ip_restriction",
            &ids::to_text(row.id),
        )
        .change(None, Some(audited(&row))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    restriction_view(&row).ok_or_else(ApiError::internal)
}

/// Lifts a running restriction. False when it is over already.
pub async fn lift(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[USERS_RESTRICT_IPS]).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(false);
    };
    let row = ip_restrictions::lift(&mut tx, id, caller.account_id)
        .await
        .map_err(db_error)?;
    if let Some(row) = &row {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "ip.restriction_lifted",
                "ip_restriction",
                &ids::to_text(row.id),
            )
            .change(Some(audited(row)), None),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(row.is_some())
}

/// The addresses in an account's own data export.
pub(crate) async fn export(conn: &mut PgConnection, account_id: Uuid) -> ApiResult<Value> {
    Ok(seen::addresses(conn, account_id, 1000)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|a| {
            json!({
                "address": a.address,
                "first_seen_at": views::time(a.first_seen_at),
                "last_seen_at": views::time(a.last_seen_at),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(kind: &str, same_device: bool, accounts: i64) -> seen::Shared {
        seen::Shared {
            account_id: Uuid::nil(),
            kind: kind.to_owned(),
            address: (kind == "ip").then(|| "203.0.113.7".to_owned()),
            same_device,
            accounts,
            last_seen_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn a_busy_address_is_never_more_than_possible() {
        assert_eq!(
            confidence(&shared("browser", false, 0)),
            LinkConfidence::Strong
        );
        assert_eq!(
            confidence(&shared("login", false, 0)),
            LinkConfidence::Strong
        );
        assert_eq!(confidence(&shared("ip", true, 2)), LinkConfidence::Likely);
        assert_eq!(
            confidence(&shared("ip", false, 2)),
            LinkConfidence::Possible
        );
        assert_eq!(
            confidence(&shared("ip", true, BUSY + 1)),
            LinkConfidence::Possible
        );
    }
}
