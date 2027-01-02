//! Deleting an account (`deleteAccount`, ADR 0019). The api hides it at once and schedules it
//! ([`schedule_erase`]); signing in again within 30 days can undo that ([`restore`]); after that
//! the worker erases it ([`erase_account`]): what goes, what stays, with its events and audit row,
//! in one transaction. The account row stays, marked deleted, so audit rows and other people's
//! records keep pointing at something; everything that says who it was goes.

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{EventType, SetKind, SetVisibility};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{DbError, DbResult};
use crate::sets::Set;
use crate::{
    accounts, audit, channels, cosmetics, developer_apps, editors, emotes, files, ids, jobs,
    notifications, outbox, set_schedules, sets, webhooks,
};

/// Locks the account row for the deletion. `None` when it is unknown or already deleted.
pub async fn lock_live(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM accounts WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(account_id)
    .fetch_optional(conn)
    .await?)
}

/// The account's emotes that stay: approved and in a set someone else owns (or the global set).
/// They lose their owner and show as made by a deleted user.
pub async fn emotes_to_keep(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT e.id FROM emotes e
         WHERE e.owner_account_id = $1 AND e.deleted_at IS NULL AND e.state = 'approved'
           AND EXISTS (SELECT 1 FROM emote_set_members m
                       JOIN emote_sets s ON s.id = m.set_id
                       WHERE m.emote_id = e.id
                         AND (s.owner_account_id IS NULL OR s.owner_account_id <> $1))
         ORDER BY e.id",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?)
}

/// Every other emote of the account, not deleted yet: these are taken down with the account.
pub async fn emotes_to_remove(
    conn: &mut PgConnection,
    account_id: Uuid,
    keep: &[Uuid],
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM emotes
         WHERE owner_account_id = $1 AND deleted_at IS NULL AND NOT (id = ANY($2))
         ORDER BY id",
    )
    .bind(account_id)
    .bind(keep)
    .fetch_all(conn)
    .await?)
}

/// Kept emotes lose their owner.
pub async fn disown_emotes(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE emotes SET owner_account_id = NULL, upload_country = NULL, updated_at = now()
          WHERE id = ANY($1)",
    )
    .bind(ids)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// The account's deleted emotes (those deleted now and before) lose their owner.
pub async fn disown_deleted(conn: &mut PgConnection, account_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE emotes SET owner_account_id = NULL, upload_country = NULL, updated_at = now()
          WHERE owner_account_id = $1 AND deleted_at IS NOT NULL",
    )
    .bind(account_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Free text staff or the account wrote about the account, as audit rows carry it (a note's
/// `body`, a hold's `reason`, a report's `note`, an app's `description` and addresses, or all of
/// `app` as its owner's own changes carry it): erasure takes these keys out of every row about
/// the account, and keeps the rest of the row (who did what, when).
const AUDIT_TEXT_KEYS: &[&str] = &[
    "body",
    "reason",
    "note",
    "description",
    "homepage",
    "redirect_path",
    "redirect_uris",
    "app",
    // An imported emote's ID at 7TV, BTTV or FFZ, which names its owner there.
    "external_id",
];

/// Takes [`AUDIT_TEXT_KEYS`] out of the audit rows `scope` finds.
fn scrub_sql(scope: &str) -> String {
    format!(
        "UPDATE audit_log
            SET before_json = CASE WHEN jsonb_typeof(before_json) = 'object'
                                   THEN before_json - $1::text[] ELSE before_json END,
                after_json = CASE WHEN jsonb_typeof(after_json) = 'object'
                                  THEN after_json - $1::text[] ELSE after_json END
          WHERE {scope}"
    )
}

/// Removes what staff wrote about the account's emotes and developer apps: the notes on them, the
/// reasons of their reviews, and the free text of the audit rows about them and about the reports
/// on them, on its profile pictures and on its offline screens. Call it while all of them are still
/// the account's.
async fn scrub_belongings(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    let emotes: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM emotes WHERE owner_account_id = $1")
        .bind(account_id)
        .fetch_all(&mut *conn)
        .await?;
    // Its apps may be gone already (asking for deletion ends them), so the audit rows of its own
    // changes name them too.
    let owned: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM developer_apps WHERE owner_id = $1")
        .bind(account_id)
        .fetch_all(&mut *conn)
        .await?;
    let mut apps: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT target_id FROM audit_log
          WHERE actor_account_id = $1 AND target_kind = 'developer_app'
            AND action LIKE 'account.app\\_%' AND target_id IS NOT NULL",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let reports: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE reports SET resolution = NULL
          WHERE emote_id = ANY($1)
             OR avatar_id = ANY(ARRAY(SELECT id FROM account_avatars WHERE account_id = $2))
             OR offline_screen_id = ANY(ARRAY(SELECT id FROM offline_screens WHERE account_id = $2))
          RETURNING id",
    )
    .bind(&emotes)
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let texts = |ids: &[Uuid]| ids.iter().map(|id| ids::to_text(*id)).collect::<Vec<_>>();
    apps.extend(texts(&owned));
    for (kind, action, ids) in [
        ("emote", "emote.%", texts(&emotes)),
        ("developer_app", "developer_app.%", apps.clone()),
        ("developer_app", "account.app\\_%", apps),
        ("report", "report.%", texts(&reports)),
    ] {
        sqlx::query(&scrub_sql(
            "target_kind = $2 AND target_id = ANY($3) AND action LIKE $4",
        ))
        .bind(AUDIT_TEXT_KEYS)
        .bind(kind)
        .bind(ids)
        .bind(action)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query("DELETE FROM emote_notes WHERE emote_id = ANY($1)")
        .bind(&emotes)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE emotes SET review_reason = NULL, personal_review_reason = NULL
          WHERE id = ANY($1)
            AND (review_reason IS NOT NULL OR personal_review_reason IS NOT NULL)",
    )
    .bind(&emotes)
    .execute(conn)
    .await?;
    Ok(())
}

/// The roles a notification names people by: `<role>_id` and `<role>_name` in its payload.
const NOTICE_ROLES: &[&str] = &["owner", "editor", "actor", "from", "to"];
/// The notifications that name other people (a gift names its giver as `from`).
const NOTICES_WITH_NAMES: &[&str] = &[
    "editor.added",
    "editor.changed",
    "editor.removed",
    "set.editor_added",
    "emote.merged",
    "emote.transferred",
    "emote.transfer_requested",
    "emote.transfer_declined",
    "emote.transfer_cancelled",
    "subscription.gift_received",
    "staff.message",
];

/// Takes the account's name out of other people's notifications. Its ID stays, which names nobody
/// any more.
async fn forget_name(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE notifications n
            SET payload = CASE WHEN n.payload #>> '{from,id}' = $1
                               THEN (n.payload - named.keys) #- '{from,display_name}'
                               ELSE n.payload - named.keys END
           FROM (SELECT o.id, ARRAY(SELECT role || '_name' FROM unnest($2::text[]) AS role
                                     WHERE o.payload ->> (role || '_id') = $1) AS keys
                   FROM notifications o WHERE o.kind = ANY($3)) named
          WHERE named.id = n.id
            AND (cardinality(named.keys) > 0 OR n.payload #>> '{from,id}' = $1)",
    )
    .bind(ids::to_text(account_id))
    .bind(NOTICE_ROLES)
    .bind(NOTICES_WITH_NAMES)
    .execute(conn)
    .await?;
    Ok(())
}

/// Wrong redeem codes are counted per account and per IP address for a quarter of an hour
/// (`redeem_failures`): rows older than an hour go.
pub async fn prune_redeem_failures(conn: &mut PgConnection) -> DbResult<u64> {
    Ok(
        sqlx::query("DELETE FROM redeem_failures WHERE window_start < now() - interval '1 hour'")
            .execute(conn)
            .await?
            .rows_affected(),
    )
}

/// How long the audit log keeps the ordinary edits of a set's emotes: a year, and long enough into
/// the next one to look back on it (ADR 0066).
const SET_EDITS_KEPT_DAYS: i32 = 400;

/// Deletes the audit rows of emotes that a set's owner or their account editors added, removed or
/// renamed in it, once they are older than [`SET_EDITS_KEPT_DAYS`]: the oldest first, at most
/// `limit`. Staff's edits of someone's set have no subject; they and every other row stay.
pub async fn prune_set_edits(conn: &mut PgConnection, limit: i64) -> DbResult<u64> {
    Ok(sqlx::query(
        "DELETE FROM audit_log WHERE id IN (
             SELECT id FROM audit_log
              WHERE subject_account_id IS NOT NULL
                AND action IN ('set.emote_added', 'set.emote_removed', 'set.emote_updated')
                AND created_at < now() - make_interval(days => $1)
              ORDER BY created_at LIMIT $2)",
    )
    .bind(SET_EDITS_KEPT_DAYS)
    .bind(limit)
    .execute(conn)
    .await?
    .rows_affected())
}

/// Ends the account's places as an editor with what rested on them, as removing the editor does
/// (ADR 0014, `editors::end_with_place` of the api): the per-set grants it gave and had there, the
/// sets on the owner's channels that go with the place, and the webhooks it set up there. Audited
/// on the owner's account by nobody. The owner is told which channel shows no set now and which
/// webhook is off, without a name.
async fn end_places(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    let owners: Vec<Uuid> = sqlx::query_scalar(
        "SELECT account_id FROM account_editors WHERE editor_id = $1 ORDER BY account_id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    for owner in owners {
        editors::lock_owner(conn, owner).await?;
        let only = editors::scoped_sets(conn, owner, account_id).await?;
        let Some(place) = editors::remove(conn, owner, account_id).await? else {
            continue;
        };
        let only: Vec<String> = only.iter().map(|id| ids::to_text(*id)).collect();
        ended(
            conn,
            owner,
            ("account.editor_removed", "account", owner),
            json!({
                "editor_id": ids::to_text(account_id),
                "permissions": place.permissions,
                "all_sets": place.all_sets,
                "set_ids": only,
            }),
            json!({ "reason": "account_deleted" }),
        )
        .await?;
        for gone in editors::drop_set_grants(conn, owner, account_id).await? {
            ended(
                conn,
                owner,
                ("set.editor_removed", "set", gone.set_id),
                json!({ "account_id": ids::to_text(gone.account_id) }),
                json!({ "reason": "account_deleted" }),
            )
            .await?;
        }
        if place
            .permissions
            .iter()
            .any(|p| p == "sets" || p == "channels")
        {
            clear_shown_sets(conn, owner, account_id).await?;
        }
        turn_off_webhooks(conn, owner, account_id).await?;
    }
    // The ones it gave without a place, as staff.
    let rest: Vec<(Uuid, Uuid, Option<Uuid>)> = sqlx::query_as(
        "DELETE FROM set_editors g USING emote_sets s
          WHERE s.id = g.set_id AND g.granted_by = $1
            AND s.owner_account_id IS DISTINCT FROM $1
         RETURNING g.set_id, g.account_id, s.owner_account_id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    for (set, editor, owner) in rest {
        ended(
            conn,
            owner,
            ("set.editor_removed", "set", set),
            json!({ "account_id": ids::to_text(editor) }),
            json!({ "reason": "account_deleted" }),
        )
        .await?;
    }
    Ok(())
}

/// One audit row of [`end_places`]: the action, the kind of its target and the target.
async fn ended(
    conn: &mut PgConnection,
    owner: impl Into<Option<Uuid>>,
    (action, target_kind, target): (&str, &str, Uuid),
    before: Value,
    after: Value,
) -> DbResult<()> {
    audit::write_for(
        conn,
        &audit::NewEntry {
            actor: None,
            action,
            target_kind,
            target_id: &ids::to_text(target),
            before: Some(before),
            after: Some(after),
        },
        owner.into(),
    )
    .await?;
    Ok(())
}

/// Takes the sets that go with `editor`'s place off `owner`'s channels, and out of the way back
/// from a running set schedule (ADR 0065). Clients and the owner hear of it.
async fn clear_shown_sets(conn: &mut PgConnection, owner: Uuid, editor: Uuid) -> DbResult<()> {
    let theirs = channels::lock_for_account(conn, owner).await?;
    let gone = editors::sets_shown_for(conn, owner, editor).await?;
    if gone.is_empty() {
        return Ok(());
    }
    for ch in &theirs {
        set_schedules::forget_normal(conn, ch.id, &gone).await?;
        let Some(active) = ch.active_set_id.filter(|id| gone.contains(id)) else {
            continue;
        };
        let name = sets::get(conn, active).await?.map(|s| s.name);
        channels::set_active_set(conn, ch.id, None).await?;
        outbox::publish(
            conn,
            &outbox::NewEvent {
                event_type: EventType::ChannelActiveSetChanged,
                topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                set_id: None,
                payload: json!({ "set_id": null }),
            },
        )
        .await?;
        ended(
            conn,
            owner,
            ("channel.settings_changed", "channel", ch.id),
            json!({ "active_set_id": ids::to_text(active) }),
            json!({ "active_set_id": null, "reason": "editor_removed" }),
        )
        .await?;
        notifications::create(
            conn,
            owner,
            "channel.active_set_changed",
            &json!({
                "platform": ch.platform,
                "channel_id": ch.platform_channel_id,
                "login": ch.login,
                "set_id": ids::to_text(active),
                "set_name": name,
                "reason": "editor_removed",
            }),
        )
        .await?;
    }
    Ok(())
}

/// Turns off the webhooks `editor` set up on `owner`'s channels, and tells the owner.
async fn turn_off_webhooks(conn: &mut PgConnection, owner: Uuid, editor: Uuid) -> DbResult<()> {
    for hook in webhooks::disable_of_editor(conn, owner, editor).await? {
        ended(
            conn,
            owner,
            ("channel.webhook_updated", "webhook", hook.id),
            json!({ "enabled": true }),
            json!({ "enabled": false, "reason": "editor_removed" }),
        )
        .await?;
        let Some(ch) = channels::get(conn, hook.channel_id).await? else {
            continue;
        };
        notifications::create(
            conn,
            owner,
            "webhook.disabled",
            &json!({
                "webhook_id": ids::to_text(hook.id),
                "platform": ch.platform,
                "channel_id": ch.platform_channel_id,
                "login": ch.login,
                "url": cyex_tv_shared::webhooks::redacted(&hook.url),
                "reason": "editor_removed",
            }),
        )
        .await?;
    }
    Ok(())
}

/// A role `r` that takes something away and gives nothing that not everyone has. Only these follow
/// a person to a new account: nobody gets a staff role back that way.
const ONLY_LIMITS: &str = "r.system IS NULL
    AND EXISTS (SELECT 1 FROM role_permissions d WHERE d.role_id = r.id AND d.effect = 'deny')
    AND NOT EXISTS (SELECT 1 FROM role_permissions a
                     WHERE a.role_id = r.id AND a.effect = 'allow'
                       AND NOT EXISTS (SELECT 1 FROM role_permissions e
                                         JOIN roles u ON u.id = e.role_id AND u.system = 'user'
                                        WHERE e.permission = a.permission AND e.effect = 'allow'))";

/// Keeps what limits the account with each of its logins (`identity_holds`), next to the holds a
/// trigger keeps there: roles that only take something away, that staff revoked an app, and the
/// scopes staff took off one. Run it while the account still has its roles, apps and logins.
async fn keep_limits(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    sqlx::query(&format!(
        "WITH held AS (
             SELECT (SELECT array_agg(r.id ORDER BY r.id)
                       FROM account_roles ar JOIN roles r ON r.id = ar.role_id
                      WHERE ar.account_id = $1 AND {ONLY_LIMITS}) AS role_ids,
                    (SELECT min(revoked_at) FROM developer_apps WHERE owner_id = $1) AS revoked_at,
                    (SELECT array_agg(DISTINCT scope)
                       FROM developer_apps, unnest(blocked_scopes) AS scope
                      WHERE owner_id = $1) AS scopes)
         INSERT INTO identity_holds AS h (platform, platform_user_id, account_id,
                                          denied_role_ids, app_revoked_at, app_blocked_scopes)
         SELECT i.platform, i.platform_user_id, $1, held.role_ids, held.revoked_at, held.scopes
           FROM identities i, held
          WHERE i.account_id = $1
            AND (held.role_ids IS NOT NULL OR held.revoked_at IS NOT NULL
                 OR held.scopes IS NOT NULL)
         ON CONFLICT (platform, platform_user_id) DO UPDATE
            SET account_id = EXCLUDED.account_id,
                denied_role_ids = (SELECT array_agg(DISTINCT x)
                                     FROM unnest(h.denied_role_ids || EXCLUDED.denied_role_ids) x),
                app_revoked_at = least(h.app_revoked_at, EXCLUDED.app_revoked_at),
                app_blocked_scopes = (SELECT array_agg(DISTINCT x)
                                        FROM unnest(h.app_blocked_scopes
                                                    || EXCLUDED.app_blocked_scopes) x),
                held_at = now()"
    ))
    .bind(account_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The scopes a stand-in app can have ([`return_limits`]); it needs one.
const STAND_IN_SCOPES: &[&str] = &[
    "editors.read",
    "cosmetics.select",
    "channels.active_set",
    "sets.emotes",
];

/// Puts what [`keep_limits`] kept with a login on the account that has it now: the roles that are
/// still there and still only limit, and an app standing in for the revoked or limited one, which
/// staff can restore or give scopes back like any other. Audited by nobody. The caller uses up the
/// hold.
pub(crate) async fn return_limits(
    conn: &mut PgConnection,
    account_id: Uuid,
    profile: accounts::Profile<'_>,
) -> DbResult<()> {
    type Kept = (
        Option<Vec<Uuid>>,
        Option<DateTime<Utc>>,
        Option<Vec<String>>,
    );
    let kept: Option<Kept> = sqlx::query_as(
        "SELECT denied_role_ids, app_revoked_at, app_blocked_scopes FROM identity_holds
          WHERE platform = $1 AND platform_user_id = $2 FOR UPDATE",
    )
    .bind(profile.platform)
    .bind(profile.platform_user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((role_ids, revoked_at, scopes)) = kept else {
        return Ok(());
    };
    let given: Vec<(Uuid, String)> = sqlx::query_as(&format!(
        "INSERT INTO account_roles (account_id, role_id)
         SELECT $1, r.id FROM roles r WHERE r.id = ANY($2) AND {ONLY_LIMITS}
         ON CONFLICT DO NOTHING
         RETURNING role_id, (SELECT n.name FROM roles n WHERE n.id = account_roles.role_id)"
    ))
    .bind(account_id)
    .bind(role_ids.unwrap_or_default())
    .fetch_all(&mut *conn)
    .await?;
    for (id, name) in given {
        audit::write(
            conn,
            &audit::NewEntry {
                actor: None,
                action: "role.assigned",
                target_kind: "account",
                target_id: &ids::to_text(account_id),
                before: None,
                after: Some(json!({
                    "role_id": ids::to_text(id),
                    "role": name,
                    "via": "identity",
                    "platform": profile.platform,
                })),
            },
        )
        .await?;
    }

    let scopes = scopes.unwrap_or_default();
    let (has_revoked, has_blocked) = developer_apps::owner_holds(conn, account_id).await?;
    if (revoked_at.is_none() || has_revoked) && scopes.iter().all(|s| has_blocked.contains(s)) {
        return Ok(());
    }
    // With every scope taken off there is none left to sign in with: the same as revoked.
    let free = STAND_IN_SCOPES
        .iter()
        .find(|s| !scopes.iter().any(|blocked| blocked == *s));
    let revoked_at = revoked_at.or_else(|| free.is_none().then(Utc::now));
    let app: Uuid = sqlx::query_scalar(
        "INSERT INTO developer_apps (id, client_id, owner_id, name, scopes, device_sign_in,
                                     revoked_at, blocked_scopes)
         VALUES ($1, 'cyex_app_' || left(translate(replace(gen_random_uuid()::text, '-', ''),
                                                   '0189', 'wxyz'), 20),
                 $2, 'Earlier app', ARRAY[$3::text], true, $4, $5)
         RETURNING id",
    )
    .bind(ids::new_id())
    .bind(account_id)
    .bind(free.copied().unwrap_or(STAND_IN_SCOPES[0]))
    .bind(revoked_at)
    .bind(&scopes)
    .fetch_one(&mut *conn)
    .await?;
    audit::write(
        conn,
        &audit::NewEntry {
            actor: None,
            action: if revoked_at.is_some() {
                "developer_app.revoked"
            } else {
                "developer_app.scopes_changed"
            },
            target_kind: "developer_app",
            target_id: &ids::to_text(app),
            before: None,
            after: Some(json!({
                "owner_id": ids::to_text(account_id),
                "blocked_scopes": scopes,
                "via": "identity",
                "platform": profile.platform,
            })),
        },
    )
    .await?;
    Ok(())
}

/// Removes everything else that belongs to or names the account, then marks it deleted. The
/// caller has taken the account's emotes out of sets and deleted or disowned them, and deleted
/// its sets and channels, publishing their events first.
///
/// Staff notes on the account go, its restrictions keep their dates but lose their reasons, and
/// the audit rows about it (its subject, or the account as target) lose their free text
/// ([`AUDIT_TEXT_KEYS`]). Its name goes from other people's notifications too.
///
/// What stays on purpose: which campaigns it claimed and which redeem codes it used, with the
/// dates and nothing that leads to a payment, so an offer can't be had twice by deleting the
/// account and a code's uses stay counted. And `identity_holds` keeps the platform user ID of a restricted or blocked
/// account's identities (written by a trigger when the identities go, below), with the hold's
/// dates and no name or reason, so the same Twitch or Kick user can't sign in fresh to escape a
/// restriction (ban evasion; ADR 0019, amendment 2026/11/20). It is used up when that identity
/// signs in again. The same row keeps the other limits staff put on the account ([`keep_limits`]).
pub async fn erase(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    sqlx::query(&scrub_sql(
        "subject_account_id = $2 OR (target_kind = 'account' AND target_id = $3)",
    ))
    .bind(AUDIT_TEXT_KEYS)
    .bind(account_id)
    .bind(ids::to_text(account_id))
    .execute(&mut *conn)
    .await?;
    forget_name(conn, account_id).await?;
    keep_limits(conn, account_id).await?;
    // Open transfer requests the account is a party to can't go ahead: each is closed as
    // cancelled, audited with no actor (nobody did it), like an expiry.
    let closed: Vec<(Uuid, Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(
        "UPDATE emote_transfer_requests
            SET state = 'cancelled', resolved_at = now(), resolved_by = NULL
          WHERE state = 'pending'
            AND (from_account_id = $1 OR to_account_id = $1 OR requested_by = $1)
          RETURNING id, emote_id, from_account_id, to_account_id, requested_by",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    for (id, emote, from, to, by) in closed {
        audit::write_for(
            conn,
            &audit::NewEntry {
                actor: None,
                action: "emote.transfer_cancelled",
                target_kind: "emote",
                target_id: &ids::to_text(emote),
                before: Some(json!({
                    "request_id": ids::to_text(id),
                    "from_id": ids::to_text(from),
                    "to_id": ids::to_text(to),
                    "requested_by": ids::to_text(by),
                })),
                after: Some(json!({ "reason": "account_deleted" })),
            },
            // The owner's feed, unless the owner is the one going.
            (from != account_id).then_some(from),
        )
        .await?;
    }
    // A subscription that may still renew at Polar is revoked there before its row goes, by the
    // worker (retried until Polar answers, audited): an erased account is never charged again.
    for subscription in crate::polar_subscriptions::live_ids_of_account(conn, account_id).await? {
        crate::polar_subscriptions::queue_revoke(
            conn,
            account_id,
            &subscription,
            "account_erased",
            "revoke",
            None,
        )
        .await?;
    }
    for sql in [
        "DELETE FROM staff_notes WHERE account_id = $1",
        // Where it was used from (ADR 0097), and who placed or lifted an address's restriction.
        "DELETE FROM account_seen WHERE account_id = $1",
        "UPDATE ip_restrictions SET created_by = NULL WHERE created_by = $1",
        "UPDATE ip_restrictions SET lifted_by = NULL WHERE lifted_by = $1",
        "UPDATE emotes SET uploaded_by = NULL, upload_country = NULL WHERE uploaded_by = $1",
        "DELETE FROM oauth_states WHERE link_account_id = $1",
        "DELETE FROM app_auth_codes WHERE account_id = $1",
        "DELETE FROM idempotency_keys WHERE account_id = $1",
        // Direct uploads (ADR 0036): open ones expire now, and the worker's clean-up deletes
        // their bytes, then the rows; finalized rows go within a day.
        "UPDATE direct_uploads SET expires_at = least(expires_at, now())
            WHERE account_id = $1 AND finalized_at IS NULL",
        "UPDATE account_restrictions SET reason = NULL WHERE account_id = $1",
        "UPDATE planner_tasks SET assignee_id = NULL, revision = revision + 1 WHERE assignee_id = $1",
        "UPDATE set_activity SET actor = NULL WHERE actor = $1",
        "DELETE FROM set_editors WHERE account_id = $1",
        "DELETE FROM account_editors WHERE account_id = $1 OR editor_id = $1",
        "DELETE FROM cosmetic_selections WHERE account_id = $1",
        "DELETE FROM badge_entitlements WHERE account_id = $1",
        "DELETE FROM paint_entitlements WHERE account_id = $1",
        // What subscriber rewards gave it (ADR 0050).
        "DELETE FROM subscriber_reward_grants WHERE account_id = $1",
        // The gift goals it reached (ADR 0053).
        "DELETE FROM event_gift_goal_grants WHERE account_id = $1",
        // Event sets it earned (ADR 0044).
        "DELETE FROM event_set_holders WHERE account_id = $1",
        // Messages staff wrote to it (ADR 0123); one that went to nobody else goes with it. Before the
        // notifications, in the order a withdrawal locks them.
        "DELETE FROM staff_messages m USING staff_message_recipients r
          WHERE r.message_id = m.id AND r.account_id = $1
            AND NOT EXISTS (SELECT 1 FROM staff_message_recipients o
                            WHERE o.message_id = m.id AND o.account_id <> $1)",
        "DELETE FROM staff_message_recipients WHERE account_id = $1",
        "DELETE FROM notifications WHERE account_id = $1",
        // Which site announcements in its inbox it read (ADR 0075).
        "DELETE FROM announcement_reads WHERE account_id = $1",
        "DELETE FROM hidden_emotes WHERE account_id = $1",
        "DELETE FROM hidden_creators WHERE account_id = $1 OR creator_id = $1",
        "DELETE FROM emote_favorites WHERE account_id = $1",
        "DELETE FROM emote_favorite_versions WHERE account_id = $1",
        "DELETE FROM account_prefs WHERE account_id = $1",
        "DELETE FROM paint_studio_history WHERE account_id = $1",
        "DELETE FROM account_roles WHERE account_id = $1",
        // Subscription periods (ADR 0047): the account is gone, so its time as a subscriber goes too.
        "DELETE FROM account_subscriptions WHERE account_id = $1",
        "DELETE FROM polar_subscriptions WHERE account_id = $1",
        "DELETE FROM uploader_karma WHERE account_id = $1",
        "DELETE FROM uploader_karma_events WHERE account_id = $1",
        "UPDATE uploader_karma_events SET actor = NULL WHERE actor = $1",
        // Its numbers at the end of each year (ADR 0066); no foreign key says so.
        "DELETE FROM yearly_stats WHERE scope = 'account' AND subject_id = $1",
        // Imports (ADR 0043): the jobs with what happened per emote, and which provider emotes
        // the account brought in (they tie it to its 7TV, BTTV or FFZ account).
        "DELETE FROM emote_imports WHERE account_id = $1",
        "DELETE FROM imported_emotes WHERE account_id = $1",
        // Campaigns (ADR 0056, ADR 0060): what it was offered and did for them. That it claimed
        // one stays, without the checkout and the subscription (see above).
        "DELETE FROM campaign_rule_fires WHERE account_id = $1",
        "DELETE FROM campaign_rule_fire_keys WHERE account_id = $1",
        "DELETE FROM campaign_claims WHERE account_id = $1 AND claimed_at IS NULL",
        "UPDATE campaign_claims SET checkout_id = NULL, polar_subscription_id = NULL,
                                    dismissed_at = NULL
            WHERE account_id = $1",
        // Redeem codes (ADR 0016): a use counts for its code, without the payment it came with.
        "DELETE FROM code_redemptions WHERE account_id = $1 AND status <> 'done'",
        "UPDATE code_redemptions SET provider_transaction_id = NULL, held_until = NULL
            WHERE account_id = $1",
        "UPDATE reports SET reporter_id = NULL WHERE reporter_id = $1",
        // Bug reports (ADR 0062) stay for staff, without who filed or holds them.
        "UPDATE bug_reports SET reporter_id = NULL WHERE reporter_id = $1",
        "UPDATE bug_reports SET assignee_id = NULL WHERE assignee_id = $1",
        // Seasonal links (ADR 0063) stay, without who suggested or reported them.
        "UPDATE seasonal_links SET created_by = NULL WHERE created_by = $1",
        "UPDATE seasonal_link_reports SET reporter_id = NULL WHERE reporter_id = $1",
        "UPDATE emote_set_members SET added_by = NULL WHERE added_by = $1",
        // The memberships kept for restoring a deleted emote (7 days) forget who added them too.
        "UPDATE emote_deleted_members SET added_by = NULL WHERE added_by = $1",
        // Developer apps (ADR 0083) go first: their trigger signs out everyone they signed in.
        "DELETE FROM developer_apps WHERE owner_id = $1",
        "UPDATE developer_apps SET revoked_by = NULL WHERE revoked_by = $1",
        "DELETE FROM app_device_grants WHERE account_id = $1",
        "DELETE FROM app_device_code_misses WHERE account_id = $1",
        "DELETE FROM sessions WHERE account_id = $1",
        "DELETE FROM api_keys WHERE account_id = $1",
        // Staff-made API tokens (ADR 0091); those they made for others forget who did.
        "DELETE FROM issued_tokens WHERE account_id = $1",
        "UPDATE issued_tokens SET created_by = NULL WHERE created_by = $1",
        "DELETE FROM webhooks WHERE channel_id IN (SELECT id FROM channels WHERE account_id = $1)",
        "UPDATE webhooks SET created_by = NULL WHERE created_by = $1",
        // Set schedules (ADR 0065) stay on their channel, without who made them.
        "UPDATE set_schedules SET created_by = NULL WHERE created_by = $1",
        // Set themes (ADR 0063) stay on their set, without who made and filled them.
        "UPDATE set_themes SET created_by = NULL WHERE created_by = $1",
        "UPDATE set_theme_versions SET picked_by = NULL WHERE picked_by = $1",
        "UPDATE accounts SET all_cosmetics_by = NULL WHERE all_cosmetics_by = $1",
        "UPDATE accounts SET instant_approval_by = NULL WHERE instant_approval_by = $1",
        // Profile pictures (ADR 0051): the pictures go in `erase_account` (their files are
        // queued there); its restrictions go, and others' forget who placed or lifted them.
        "DELETE FROM avatar_restrictions WHERE account_id = $1",
        "DELETE FROM avatar_upload_attempts WHERE account_id = $1",
        "UPDATE avatar_restrictions SET created_by = NULL WHERE created_by = $1",
        "UPDATE avatar_restrictions SET lifted_by = NULL WHERE lifted_by = $1",
        // The block list keeps a hash and which moderator blocked it, never the uploader.
        "UPDATE avatar_blocked_hashes SET created_by = NULL WHERE created_by = $1",
        // Offline screens (ADR 0093), the same way.
        "DELETE FROM offline_screen_restrictions WHERE account_id = $1",
        "DELETE FROM offline_screen_upload_attempts WHERE account_id = $1",
        "UPDATE offline_screen_restrictions SET created_by = NULL WHERE created_by = $1",
        "UPDATE offline_screen_restrictions SET lifted_by = NULL WHERE lifted_by = $1",
        "UPDATE offline_screen_blocked_hashes SET created_by = NULL WHERE created_by = $1",
        "DELETE FROM identities WHERE account_id = $1",
        "UPDATE accounts SET deleted_at = coalesce(deleted_at, now()), erase_after = NULL
          WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(account_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

// The 30-day undo window (ADR 0019)

/// How long a deleted account can be restored before the worker erases it.
pub const UNDO_DAYS: i64 = 30;

/// Hides the account at once and schedules it to be erased at `erase_after`: it reads as deleted
/// everywhere (profile, sets, emotes, channels, search), but keeps everything until then. Its
/// sessions go, and chat clients hear that its channels, personal set and cosmetics went quiet.
/// False when it was already deleted.
pub async fn schedule_erase(
    conn: &mut PgConnection,
    account_id: Uuid,
    erase_after: DateTime<Utc>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE accounts SET deleted_at = now(), erase_after = $2
          WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(account_id)
    .bind(erase_after)
    .execute(&mut *conn)
    .await?;
    if done.rows_affected() == 0 {
        return Ok(false);
    }
    crate::sessions::delete_for_account(&mut *conn, account_id, None).await?;
    // Developer keys end with the account (ADR 0033); its channels' webhooks stop with it.
    crate::api_keys::delete_for_account(conn, account_id).await?;
    crate::issued_tokens::delete_for_account(conn, account_id).await?;
    crate::webhooks::delete_for_account(conn, account_id).await?;
    // So do its developer apps (ADR 0083) and every sign-in they made; one staff revoked or
    // limited stays, dead, so undoing this doesn't clear it (ADR 0100).
    crate::developer_apps::close_for_owner(conn, account_id).await?;
    announce(conn, account_id, false).await?;
    Ok(true)
}

/// Undoes [`schedule_erase`] while the window is open: the account, its sets, emotes and channels
/// show again, and chat clients hear them back. Blocked accounts stay deleted. False when there
/// is nothing to restore (never deleted, erased already, past the window, or blocked).
pub async fn restore(conn: &mut PgConnection, account_id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE accounts SET deleted_at = NULL, erase_after = NULL
          WHERE id = $1 AND erase_after > now()
            AND (blocked_at IS NULL OR blocked_until <= now())",
    )
    .bind(account_id)
    .execute(&mut *conn)
    .await?;
    if done.rows_affected() == 0 {
        return Ok(false);
    }
    announce(conn, account_id, true).await?;
    Ok(true)
}

/// Accounts whose window has passed, the longest overdue first, at most `limit`.
pub async fn due_for_erase(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM accounts WHERE erase_after <= now() ORDER BY erase_after, id LIMIT $1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Events for chat clients when an account is hidden (`shown: false`) or restored: each channel's
/// active set, the personal set, and the cosmetics shown. Every topic is public, and nothing
/// here names the account.
async fn announce(conn: &mut PgConnection, account_id: Uuid, shown: bool) -> DbResult<()> {
    let user_topics: Vec<String> = accounts::identities(conn, account_id)
        .await?
        .iter()
        .map(|i| outbox::user_topic(i.platform, &i.platform_user_id))
        .collect();
    for ch in channels::list_for_account(conn, account_id).await? {
        let Some(active) = ch.active_set_id else {
            continue;
        };
        let set_id = shown.then_some(active);
        outbox::publish(
            conn,
            &outbox::NewEvent {
                event_type: EventType::ChannelActiveSetChanged,
                topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                set_id,
                payload: json!({ "set_id": set_id.map(ids::to_text) }),
            },
        )
        .await?;
    }
    // Other accounts' channels showing one of its sets (ADR 0048) stop or start showing it too.
    for set in sets::list_for_owner(conn, account_id).await? {
        for ch in channels::using_set(conn, set.id).await? {
            if ch.account_id == account_id {
                continue;
            }
            let set_id = shown.then_some(set.id);
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::ChannelActiveSetChanged,
                    topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                    set_id,
                    payload: json!({ "set_id": set_id.map(ids::to_text) }),
                },
            )
            .await?;
        }
    }
    if user_topics.is_empty() {
        return Ok(());
    }
    if let Some(set) = sets::personal_for(conn, account_id).await? {
        let mut topics = user_topics.clone();
        topics.push(outbox::set_topic(set.id));
        // The further ones staff made (ADR 0120) go and come back with it.
        for extra in sets::list_for_owner(conn, account_id).await? {
            if extra.is_extra {
                topics.push(outbox::set_topic(extra.id));
            }
        }
        outbox::publish(
            conn,
            &outbox::NewEvent {
                event_type: EventType::PersonalUpdated,
                topics,
                set_id: Some(set.id),
                payload: json!({ "set_id": ids::to_text(set.id) }),
            },
        )
        .await?;
    }
    // Coming back, only what it may show now: its subscription can have ended meanwhile.
    let (badge, paint) = if shown {
        cosmetics::shown_selection(conn, account_id).await?
    } else {
        cosmetics::selection(conn, account_id).await?
    };
    let (_, font) = cosmetics::font(conn, account_id).await?;
    if badge.is_some() || paint.is_some() || font.is_some() {
        let (badge, paint, font) = if shown {
            (badge, paint, font)
        } else {
            (None, None, None)
        };
        outbox::publish(
            conn,
            &outbox::NewEvent {
                event_type: EventType::UserCosmeticsUpdated,
                topics: user_topics,
                set_id: None,
                payload: json!({
                    "badge_id": badge.map(ids::to_text),
                    "paint_id": paint.map(ids::to_text),
                    "font_id": font,
                }),
            },
        )
        .await?;
    }
    Ok(())
}

/// What erasing an account did, as counts (the audit row holds the same, and no names).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Erased {
    pub emotes_kept: u64,
    pub emotes_deleted: u64,
    /// Files queued for deletion from storage and the CDN.
    pub files_deleted: u64,
    pub sets_deleted: u64,
    pub channels_deleted: u64,
}

impl Erased {
    pub fn to_json(self) -> Value {
        json!({
            "emotes_kept": self.emotes_kept,
            "emotes_deleted": self.emotes_deleted,
            "files_deleted": self.files_deleted,
            "sets_deleted": self.sets_deleted,
            "channels_deleted": self.channels_deleted,
        })
    }
}

/// The worker job that deletes a file's objects and purges the CDN.
pub const FILES_DELETE_JOB: &str = "files.delete";

/// The topics a change to `set` goes out on: the set (unless private, ADR 0017), the channels
/// showing it, and for a personal set its owner's identities.
pub(crate) async fn set_topics(conn: &mut PgConnection, set: &Set) -> DbResult<Vec<String>> {
    let mut topics = Vec::new();
    if set.visibility != SetVisibility::Private {
        topics.push(outbox::set_topic(set.id));
    }
    for ch in channels::using_set(conn, set.id).await? {
        topics.push(outbox::channel_topic(ch.platform, &ch.platform_channel_id));
    }
    if set.kind == SetKind::Personal
        && let Some(owner) = set.owner_account_id
    {
        for identity in accounts::identities(conn, owner).await? {
            topics.push(outbox::user_topic(
                identity.platform,
                &identity.platform_user_id,
            ));
        }
    }
    Ok(topics)
}

/// Erases an account for good, as `deleteAccount` did at once before the undo window: its emotes
/// that are approved and in other people's sets stay, owned by nobody; its other emotes leave
/// every set (with events) and are deleted, and their files are queued for deletion unless
/// another live emote uses the same bytes; its channels and sets go (with events), then
/// everything else ([`erase`]); an audit row `account.deleted` with the counts is written. Its
/// places as an editor end first, while its sets still say what it put on others' channels. Run it
/// in a transaction. `NotFound` when the account is unknown or erased already.
pub async fn erase_account(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Erased> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounts
          WHERE id = $1 AND (deleted_at IS NULL OR erase_after IS NOT NULL)
          FOR UPDATE",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Err(DbError::NotFound);
    }
    let mut done = Erased::default();
    let identities = accounts::identities(conn, account_id).await?;
    scrub_belongings(conn, account_id).await?;
    end_places(conn, account_id).await?;

    // Emotes: kept ones lose their owner; the rest leave every set and are deleted.
    let keep = emotes_to_keep(conn, account_id).await?;
    let remove = emotes_to_remove(conn, account_id, &keep).await?;
    for id in &remove {
        if emotes::in_many_sets(conn, &[*id], emotes::INLINE_SLOTS).await? {
            emotes::clear_later(conn, &[*id]).await?;
            emotes::defer_set_versions(conn, true).await?;
            if emotes::delete(conn, *id).await? {
                done.emotes_deleted += 1;
            }
            emotes::defer_set_versions(conn, false).await?;
            continue;
        }
        // Every topic is public: an event never names an emote public reads hide (ADR 0092).
        let open = emotes::get(conn, *id)
            .await?
            .is_some_and(|e| e.state.open(e.private));
        for (set_id, name) in emotes::remove_from_all_sets(conn, *id).await? {
            let Some(set) = sets::get(conn, set_id).await? else {
                continue;
            };
            if set.owner_account_id == Some(account_id) || !open {
                continue;
            }
            let topics = set_topics(conn, &set).await?;
            if topics.is_empty() {
                continue;
            }
            let event_type = if set.kind == SetKind::Personal {
                EventType::PersonalUpdated
            } else {
                EventType::SetEmoteRemoved
            };
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type,
                    topics,
                    set_id: Some(set.id),
                    payload: json!({
                        "set_id": ids::to_text(set.id),
                        "emote_id": ids::to_text(*id),
                        "name": name,
                    }),
                },
            )
            .await?;
        }
        if emotes::delete(conn, *id).await? {
            done.emotes_deleted += 1;
        }
    }
    done.emotes_kept = disown_emotes(conn, &keep).await?;
    // Their files leave storage and the CDN, unless another live emote uses the same bytes.
    for file_id in files::mark_orphans_purged(conn, account_id).await? {
        jobs::enqueue(
            conn,
            FILES_DELETE_JOB,
            &json!({ "file_id": ids::to_text(file_id), "reason": "account_deleted" }),
            jobs::REMOVAL_ATTEMPTS,
        )
        .await?;
        done.files_deleted += 1;
    }
    disown_deleted(conn, account_id).await?;
    // Profile pictures (ADR 0051): the rows go; each hash's files go once nothing else names it.
    for sha in crate::avatars::delete_all(conn, account_id).await? {
        jobs::enqueue(
            conn,
            crate::avatars::DELETE_JOB,
            &json!({ "sha256": crate::avatars::hex(&sha) }),
            jobs::REMOVAL_ATTEMPTS,
        )
        .await?;
    }
    // Offline screens (ADR 0093): the same.
    crate::offline_screens::delete_all(conn, account_id).await?;

    // Channels stop showing a set; chat clients hear it before the channel goes.
    for ch in channels::list_for_account(conn, account_id).await? {
        if ch.active_set_id.is_some() {
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::ChannelActiveSetChanged,
                    topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                    set_id: None,
                    payload: json!({ "set_id": null }),
                },
            )
            .await?;
        }
        done.channels_deleted += 1;
    }
    for identity in &identities {
        channels::delete_for(conn, account_id, identity.platform).await?;
    }

    // Sets; for the personal set, chat clients drop its emotes, and cosmetics stop showing.
    let user_topics: Vec<String> = identities
        .iter()
        .map(|i| outbox::user_topic(i.platform, &i.platform_user_id))
        .collect();
    for set in sets::list_for_owner(conn, account_id).await? {
        // Another account's channel showing it (ADR 0048; its own channels are gone already)
        // loses it with the set: chat clients hear it first.
        for ch in channels::using_set(conn, set.id).await? {
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::ChannelActiveSetChanged,
                    topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                    set_id: None,
                    payload: json!({ "set_id": null }),
                },
            )
            .await?;
        }
        if set.kind == SetKind::Personal && !user_topics.is_empty() {
            let mut topics = user_topics.clone();
            topics.push(outbox::set_topic(set.id));
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::PersonalUpdated,
                    topics,
                    set_id: Some(set.id),
                    payload: json!({ "set_id": ids::to_text(set.id) }),
                },
            )
            .await?;
        }
        if sets::delete(conn, set.id).await? {
            done.sets_deleted += 1;
        }
    }
    let shown = cosmetics::selection(conn, account_id).await?;
    let (_, font) = cosmetics::font(conn, account_id).await?;
    if (shown.0.is_some() || shown.1.is_some() || font.is_some()) && !user_topics.is_empty() {
        outbox::publish(
            conn,
            &outbox::NewEvent {
                event_type: EventType::UserCosmeticsUpdated,
                topics: user_topics,
                set_id: None,
                payload: json!({ "badge_id": null, "paint_id": null, "font_id": null }),
            },
        )
        .await?;
    }

    erase(conn, account_id).await?;
    audit::write(
        conn,
        &audit::NewEntry {
            actor: Some(account_id),
            action: "account.deleted",
            target_kind: "account",
            target_id: &ids::to_text(account_id),
            before: None,
            after: Some(done.to_json()),
        },
    )
    .await?;
    Ok(done)
}
