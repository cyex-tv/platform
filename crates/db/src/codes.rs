//! Redeem codes (ADR 0016, ADR 0047, ADR 0059): batches staff make, each code stored as the sha256
//! of its normalized text (and, from ADR 0059 on, sealed with a server key so it can be revealed), who redeemed which, and the uses open checkouts hold. See the migrations
//! `20261201000001_shop.sql` and `20270106000101_code_generator.sql`.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::CosmeticKind;
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult};
use crate::ids::new_id;
use crate::shop::Bundle;

/// How long past its end an open checkout's hold still counts: a checkout finished in the last
/// second keeps its use while the provider's webhook is on its way.
pub const HOLD_GRACE_MINUTES: i64 = 10;

/// How long from its start a hold keeps that start when it is taken again.
pub const HOLD_WINDOW_MINUTES: i64 = 120;

/// The SQL for a redemption `r` that holds a use now; the interval is [`HOLD_GRACE_MINUTES`].
macro_rules! live_hold {
    () => {
        "r.status = 'pending' AND r.held_until > now() - interval '10 minutes'"
    };
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct BatchRow {
    pub id: Uuid,
    pub name: String,
    pub prefix: String,
    pub item_id: Option<Uuid>,
    pub code_count: i32,
    pub uses_per_code: i32,
    pub expires_at: Option<DateTime<Utc>>,
    pub disabled_at: Option<DateTime<Utc>>,
    pub disabled_by: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    /// One code staff typed, not generated ones (ADR 0047).
    pub custom: bool,
    pub code_length: i32,
    pub max_uses: Option<i32>,
    pub per_account_limit: Option<i32>,
    pub starts_at: Option<DateTime<Utc>>,
    pub note: String,
    pub subscription_days: Option<i32>,
    /// The subscription days of its item when the batch was made (ADR 0117).
    pub item_subscription_days: Option<i32>,
    /// Codes give their subscription days at once, without Polar's trial checkout (ADR 0055).
    pub skip_checkout: bool,
    /// Whether the subscription a trial code starts renews after the trial (ADR 0056); true for
    /// every batch made before it could be chosen.
    pub auto_renew: bool,
    /// Uses over every code.
    pub redemptions: i64,
    /// Uses held by open checkouts (ADR 0047).
    pub pending: i64,
    /// Codes turned off one by one.
    pub disabled_codes: i64,
}

const BATCH: &str = concat!(
    "b.id, b.name, b.prefix, b.item_id, b.code_count, b.uses_per_code, \
     b.expires_at, b.disabled_at, b.disabled_by, b.created_by, b.created_at, \
     b.custom, b.code_length, b.max_uses, b.per_account_limit, b.starts_at, b.note, \
     b.subscription_days, b.item_subscription_days, b.skip_checkout, b.auto_renew, \
     coalesce((SELECT sum(c.uses) FROM redeem_codes c WHERE c.batch_id = b.id), 0)::bigint AS redemptions, \
     (SELECT count(*) FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id \
       WHERE c.batch_id = b.id AND ",
    live_hold!(),
    ") AS pending, \
     (SELECT count(*) FROM redeem_codes c WHERE c.batch_id = b.id AND c.disabled_at IS NOT NULL) AS disabled_codes"
);

#[derive(Clone, Debug, Default)]
pub struct NewBatch<'a> {
    pub name: &'a str,
    pub prefix: &'a str,
    pub item_id: Option<Uuid>,
    pub uses_per_code: i32,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub custom: bool,
    pub code_length: i32,
    pub max_uses: Option<i32>,
    pub per_account_limit: Option<i32>,
    pub starts_at: Option<DateTime<Utc>>,
    pub note: &'a str,
    pub subscription_days: Option<i32>,
    /// The item's own days, given next to the batch's (ADR 0117).
    pub item_subscription_days: Option<i32>,
    pub skip_checkout: bool,
    /// The trial a code starts ends without renewing (ADR 0056). False: it renews, as before.
    pub no_auto_renew: bool,
}

/// A new code: its row ID, the sha256 of its normalized text, what staff may see of it, and the
/// code sealed with the server key when one is configured (ADR 0059).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCode {
    pub id: Uuid,
    pub hash: [u8; 32],
    pub hint: String,
    pub sealed: Option<Vec<u8>>,
}

/// Makes a batch with its cosmetics and one row per code. `NotFound` when a cosmetic doesn't
/// exist; `CodeTaken` when a code's hash exists already (a custom code used before).
pub async fn create_batch(
    conn: &mut PgConnection,
    new: &NewBatch<'_>,
    bundle: &Bundle,
    codes: &[NewCode],
) -> DbResult<BatchRow> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO code_batches (id, name, prefix, item_id, code_count, uses_per_code, expires_at, created_by,
                                   custom, code_length, max_uses, per_account_limit, starts_at, note,
                                   subscription_days, skip_checkout, auto_renew, item_subscription_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(id)
    .bind(new.name)
    .bind(new.prefix)
    .bind(new.item_id)
    .bind(i32::try_from(codes.len()).unwrap_or(i32::MAX))
    .bind(new.uses_per_code)
    .bind(new.expires_at)
    .bind(new.created_by)
    .bind(new.custom)
    .bind(new.code_length)
    .bind(new.max_uses)
    .bind(new.per_account_limit)
    .bind(new.starts_at)
    .bind(new.note)
    .bind(new.subscription_days)
    .bind(new.skip_checkout)
    .bind(!new.no_auto_renew)
    .bind(new.item_subscription_days)
    .execute(&mut *conn)
    .await?;
    for (kind, cosmetic) in bundle {
        let (badge, paint) = match kind {
            CosmeticKind::Badge => (Some(*cosmetic), None),
            CosmeticKind::Paint => (None, Some(*cosmetic)),
        };
        sqlx::query(
            "INSERT INTO code_batch_cosmetics (batch_id, badge_id, paint_id) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(badge)
        .bind(paint)
        .execute(&mut *conn)
        .await
        .map_err(|err| match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        })?;
    }
    let ids: Vec<Uuid> = codes.iter().map(|c| c.id).collect();
    let hash_vecs: Vec<Vec<u8>> = codes.iter().map(|c| c.hash.to_vec()).collect();
    let hints: Vec<&str> = codes.iter().map(|c| c.hint.as_str()).collect();
    let sealed: Vec<Option<Vec<u8>>> = codes.iter().map(|c| c.sealed.clone()).collect();
    sqlx::query(
        "INSERT INTO redeem_codes (id, batch_id, code_hash, hint, code_sealed)
         SELECT unnest($1::uuid[]), $2, unnest($3::bytea[]), unnest($4::text[]), unnest($5::bytea[])",
    )
    .bind(&ids)
    .bind(id)
    .bind(&hash_vecs)
    .bind(&hints)
    .bind(&sealed)
    .execute(&mut *conn)
    .await
    .map_err(|err| match err.as_database_error() {
        Some(db) if db.is_unique_violation() => DbError::CodeTaken,
        _ => err.into(),
    })?;
    get_batch(conn, id).await?.ok_or(DbError::NotFound)
}

/// Whether this hash can't be made into a code: one has it, or a deleted one that was used had it.
pub async fn code_taken(conn: &mut PgConnection, hash: &[u8; 32]) -> DbResult<bool> {
    Ok(!taken_hashes(conn, &[*hash]).await?.is_empty())
}

/// Whether a code with this hash exists, in any batch.
pub async fn code_exists(conn: &mut PgConnection, hash: &[u8; 32]) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM redeem_codes WHERE code_hash = $1)")
            .bind(&hash[..])
            .fetch_one(conn)
            .await?,
    )
}

/// Which of `hashes` belong to codes already, or did to used ones since deleted (ADR 0059, 0107): a new batch makes those again before it
/// is written, instead of failing on one clash.
pub async fn taken_hashes(conn: &mut PgConnection, hashes: &[[u8; 32]]) -> DbResult<Vec<[u8; 32]>> {
    let all: Vec<Vec<u8>> = hashes.iter().map(|h| h.to_vec()).collect();
    let found: Vec<Vec<u8>> = sqlx::query_scalar(
        "SELECT code_hash FROM redeem_codes WHERE code_hash = ANY($1)
          UNION
         SELECT code_hash FROM used_codes WHERE code_hash = ANY($1)",
    )
    .bind(&all)
    .fetch_all(conn)
    .await?;
    Ok(found
        .into_iter()
        .filter_map(|h| <[u8; 32]>::try_from(h.as_slice()).ok())
        .collect())
}

/// Whether the subscription a code's free trial starts renews (its batch's `auto_renew`, ADR
/// 0056). `None` when the code or its batch is gone.
pub async fn auto_renew_of_code(conn: &mut PgConnection, code: Uuid) -> DbResult<Option<bool>> {
    Ok(sqlx::query_scalar(
        "SELECT b.auto_renew FROM redeem_codes c JOIN code_batches b ON b.id = c.batch_id
          WHERE c.id = $1",
    )
    .bind(code)
    .fetch_optional(conn)
    .await?)
}

pub async fn get_batch(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<BatchRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {BATCH} FROM code_batches b WHERE b.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Batches newest first, with the total.
pub async fn batches(
    conn: &mut PgConnection,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<BatchRow>, i64)> {
    let rows = sqlx::query_as(&format!(
        "SELECT {BATCH} FROM code_batches b ORDER BY b.id DESC LIMIT $1 OFFSET $2"
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM code_batches")
        .fetch_one(conn)
        .await?;
    Ok((rows, total))
}

/// The direct cosmetics of each batch (not its item's).
pub async fn batch_bundles(
    conn: &mut PgConnection,
    batches: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<(CosmeticKind, Uuid)>>> {
    crate::shop::bundles(conn, "code_batch_cosmetics", "batch_id", batches).await
}

/// Disables a batch: none of its codes work any more. False when it was disabled already or
/// doesn't exist.
pub async fn disable_batch(conn: &mut PgConnection, id: Uuid, by: Option<Uuid>) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE code_batches SET disabled_at = now(), disabled_by = $2
         WHERE id = $1 AND disabled_at IS NULL",
    )
    .bind(id)
    .bind(by)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Locks a batch's codes and then the batch, the order redeeming takes them in: until the
/// transaction ends, no new hold can start on them.
pub async fn lock_all_of_batch(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query("SELECT 1 FROM redeem_codes WHERE batch_id = $1 ORDER BY id FOR UPDATE")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    lock_batch(conn, id).await
}

/// Deletes a disabled batch with its codes and their uses. What people got stays: badges, paints,
/// event sets and subscription days only lose the link to the code. A cosmetic an account redeemed
/// and also bought, or got from a gift goal or an event, counts as redeemed from here on, so a later
/// refund or an event taken back doesn't take it (the use that said so is gone). A used code can't be
/// made again ([`code_taken`]). False when the batch isn't disabled or doesn't exist.
pub async fn delete_batch(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let mut tx = conn.begin().await?;
    let disabled: Option<bool> = sqlx::query_scalar(
        "SELECT disabled_at IS NOT NULL FROM code_batches WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if disabled != Some(true) {
        return Ok(false);
    }
    for kind in [CosmeticKind::Badge, CosmeticKind::Paint] {
        let (table, column) = crate::shop::entitlement_table(kind);
        sqlx::query(&format!(
            "UPDATE {table} e SET source = 'code', event_id = NULL
              WHERE e.source IN ('purchase', 'gift_goal', 'event')
                AND EXISTS (SELECT 1 FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id
                             WHERE c.batch_id = $1 AND r.account_id = e.account_id
                               AND r.status = 'done')
                AND (EXISTS (SELECT 1 FROM code_batch_cosmetics bc
                              WHERE bc.batch_id = $1 AND bc.{column} = e.{column})
                     OR EXISTS (SELECT 1 FROM code_batches b
                                  JOIN shop_item_cosmetics ic ON ic.item_id = b.item_id
                                 WHERE b.id = $1 AND ic.{column} = e.{column}))"
        ))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO used_codes (code_hash)
         SELECT c.code_hash FROM redeem_codes c
          WHERE c.batch_id = $1
            AND (c.uses > 0 OR EXISTS (SELECT 1 FROM code_redemptions r
                                        WHERE r.code_id = c.id AND r.status = 'done'))
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM code_batches WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// Turns a disabled batch back on. False when it wasn't disabled or doesn't exist.
pub async fn enable_batch(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE code_batches SET disabled_at = NULL, disabled_by = NULL
         WHERE id = $1 AND disabled_at IS NOT NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct CodeRow {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub code_hash: Vec<u8>,
    pub uses: i32,
    pub hint: String,
    pub disabled_at: Option<DateTime<Utc>>,
}

const CODE: &str = "id, batch_id, code_hash, uses, hint, disabled_at";

/// The code with this hash, locked for redeeming.
pub async fn lock_code(conn: &mut PgConnection, hash: &[u8; 32]) -> DbResult<Option<CodeRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CODE} FROM redeem_codes WHERE code_hash = $1 FOR UPDATE"
    ))
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// The code with this hash, not locked: a trial's code is checked again under its lock before
/// anything is held.
pub async fn find_code(conn: &mut PgConnection, hash: &[u8; 32]) -> DbResult<Option<CodeRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CODE} FROM redeem_codes WHERE code_hash = $1"
    ))
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// Whether another account used the code that ever had a login this one has or had: a code counts
/// once per person, also after unlinking the login or erasing the account.
pub async fn used_by_login(conn: &mut PgConnection, code: Uuid, account: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM account_login_history mine
               JOIN account_login_history theirs
                 ON theirs.key = mine.key AND theirs.account_id <> mine.account_id
               JOIN code_redemptions r
                 ON r.code_id = $1 AND r.account_id = theirs.account_id AND r.status = 'done'
              WHERE mine.account_id = $2)",
    )
    .bind(code)
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// The code with this ID, locked.
pub async fn lock_code_by_id(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<CodeRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {CODE} FROM redeem_codes WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Turns one code off or back on. The code, or `None` when it doesn't exist.
pub async fn set_code_disabled(
    conn: &mut PgConnection,
    id: Uuid,
    disabled: bool,
    by: Option<Uuid>,
) -> DbResult<Option<CodeRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE redeem_codes
            SET disabled_at = CASE WHEN $2 THEN coalesce(disabled_at, now()) END,
                disabled_by = CASE WHEN $2 THEN coalesce(disabled_by, $3) END
          WHERE id = $1
          RETURNING {CODE}"
    ))
    .bind(id)
    .bind(disabled)
    .bind(by)
    .fetch_optional(conn)
    .await?)
}

/// One code of a batch as staff list it.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct CodeListRow {
    pub id: Uuid,
    pub hint: String,
    pub uses: i32,
    pub pending: i64,
    pub disabled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Kept sealed with the server key, so `codes.reveal` can show it (ADR 0059).
    pub revealable: bool,
}

/// The codes of a batch in the order they were made, with the total.
pub async fn codes_of(
    conn: &mut PgConnection,
    batch: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<CodeListRow>, i64)> {
    let rows = sqlx::query_as(concat!(
        "SELECT c.id, c.hint, c.uses, c.disabled_at, c.created_at,
                c.code_sealed IS NOT NULL AS revealable,
                (SELECT count(*) FROM code_redemptions r
                  WHERE r.code_id = c.id AND ",
        live_hold!(),
        ") AS pending
           FROM redeem_codes c WHERE c.batch_id = $1
          ORDER BY c.id LIMIT $2 OFFSET $3",
    ))
    .bind(batch)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM redeem_codes WHERE batch_id = $1")
        .bind(batch)
        .fetch_one(conn)
        .await?;
    Ok((rows, total))
}

/// One code of a batch with its sealed copy (ADR 0059), for `codes.reveal`.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct SealedCodeRow {
    pub id: Uuid,
    pub hint: String,
    pub code_sealed: Option<Vec<u8>>,
}

/// The codes of a batch with their sealed copies, in the order they were made (the order of
/// [`codes_of`]), with the total.
pub async fn sealed_codes_of(
    conn: &mut PgConnection,
    batch: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<SealedCodeRow>, i64)> {
    let rows = sqlx::query_as(
        "SELECT id, hint, code_sealed FROM redeem_codes WHERE batch_id = $1
          ORDER BY id LIMIT $2 OFFSET $3",
    )
    .bind(batch)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM redeem_codes WHERE batch_id = $1")
        .bind(batch)
        .fetch_one(conn)
        .await?;
    Ok((rows, total))
}

/// An account's use of a code: done, or held by an open checkout (ADR 0047).
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct RedemptionRow {
    pub code_id: Uuid,
    pub account_id: Uuid,
    pub status: String,
    pub held_until: Option<DateTime<Utc>>,
    pub provider_transaction_id: Option<String>,
    pub redeemed_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl RedemptionRow {
    /// A checkout that still holds its use at `now`.
    pub fn holds(&self, now: DateTime<Utc>) -> bool {
        self.status == "pending" && self.held_until.is_some_and(|t| t > now)
    }
}

const REDEMPTION: &str =
    "code_id, account_id, status, held_until, provider_transaction_id, redeemed_at, completed_at";

/// The account's row for a code, locked.
pub async fn lock_redemption(
    conn: &mut PgConnection,
    code: Uuid,
    account: Uuid,
) -> DbResult<Option<RedemptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REDEMPTION} FROM code_redemptions WHERE code_id = $1 AND account_id = $2 FOR UPDATE"
    ))
    .bind(code)
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// The row a trial's checkout belongs to, locked.
pub async fn lock_redemption_by_transaction(
    conn: &mut PgConnection,
    transaction_id: &str,
) -> DbResult<Option<RedemptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REDEMPTION} FROM code_redemptions WHERE provider_transaction_id = $1 FOR UPDATE"
    ))
    .bind(transaction_id)
    .fetch_optional(conn)
    .await?)
}

/// What counts against the limits for `except`: uses of the code and over its batch, with and
/// without the holds of open checkouts (leaving out `except`'s own on this code), and the other
/// codes of the batch `except` has used. Each open checkout holds one use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Finished uses of the code and others' live holds on it.
    pub code: i64,
    /// Finished uses over the batch and the live holds on its codes.
    pub batch: i64,
    /// Other codes of the batch the account finished using.
    pub account: i64,
    /// Finished uses of the code.
    pub code_done: i64,
    /// Finished uses over the batch.
    pub batch_done: i64,
}

pub async fn usage(
    conn: &mut PgConnection,
    code: Uuid,
    batch: Uuid,
    except: Uuid,
) -> DbResult<Usage> {
    let (code_done, code_held, batch_done, batch_held, account): (i64, i64, i64, i64, i64) =
        sqlx::query_as(concat!(
            "SELECT
            (SELECT uses FROM redeem_codes WHERE id = $1)::bigint,
            (SELECT count(*) FROM code_redemptions r
              WHERE r.code_id = $1 AND r.account_id <> $3 AND ",
            live_hold!(),
            "),
            coalesce((SELECT sum(c.uses) FROM redeem_codes c WHERE c.batch_id = $2), 0)::bigint,
            (SELECT count(*) FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id
              WHERE c.batch_id = $2 AND NOT (r.account_id = $3 AND r.code_id = $1) AND ",
            live_hold!(),
            "),
            (SELECT count(*) FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id
              WHERE c.batch_id = $2 AND r.account_id = $3 AND r.code_id <> $1
                AND r.status = 'done')",
        ))
        .bind(code)
        .bind(batch)
        .bind(except)
        .fetch_one(conn)
        .await?;
    Ok(Usage {
        code: code_done + code_held,
        batch: batch_done + batch_held,
        account,
        code_done,
        batch_done,
    })
}

/// The batch row locked, so two redeems of different codes can't both take its last use.
pub async fn lock_batch(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query("SELECT 1 FROM code_batches WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Records a use of a code by an account (replacing a hold or a cancelled checkout of it).
pub async fn record_redemption(conn: &mut PgConnection, code: Uuid, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO code_redemptions (code_id, account_id, status, completed_at)
         VALUES ($1, $2, 'done', now())
         ON CONFLICT (code_id, account_id) DO UPDATE
             SET status = 'done', held_until = NULL, completed_at = now()
             WHERE code_redemptions.status <> 'done'",
    )
    .bind(code)
    .bind(account)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE redeem_codes SET uses = uses + 1 WHERE id = $1")
        .bind(code)
        .execute(conn)
        .await?;
    Ok(())
}

/// Holds a use of a code for an account's checkout until `until`: a new hold, or one that
/// replaces an older or cancelled one. `redeemed_at` is when the hold started: it stays when that
/// is less than [`HOLD_WINDOW_MINUTES`] ago. A hold that still counts keeps its checkout; any
/// other starts without one.
pub async fn hold(
    conn: &mut PgConnection,
    code: Uuid,
    account: Uuid,
    until: DateTime<Utc>,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO code_redemptions (code_id, account_id, status, held_until)
         VALUES ($1, $2, 'pending', $3)
         ON CONFLICT (code_id, account_id) DO UPDATE
             SET status = 'pending', held_until = $3,
                 provider_transaction_id = CASE
                     WHEN code_redemptions.status = 'pending'
                          AND code_redemptions.held_until > now() - interval '10 minutes'
                     THEN code_redemptions.provider_transaction_id END,
                 redeemed_at = CASE
                     WHEN code_redemptions.redeemed_at > now() - make_interval(mins => $4)
                     THEN code_redemptions.redeemed_at ELSE now() END
             WHERE code_redemptions.status <> 'done'",
    )
    .bind(code)
    .bind(account)
    .bind(until)
    .bind(i32::try_from(HOLD_WINDOW_MINUTES).unwrap_or(120))
    .execute(conn)
    .await?;
    Ok(())
}

/// Stores the checkout of a hold.
pub async fn set_hold_transaction(
    conn: &mut PgConnection,
    code: Uuid,
    account: Uuid,
    transaction_id: &str,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE code_redemptions SET provider_transaction_id = $3
         WHERE code_id = $1 AND account_id = $2 AND status = 'pending'",
    )
    .bind(code)
    .bind(account)
    .bind(transaction_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Ends a hold that has no checkout stored: the request failed before one was saved. One with a
/// checkout is ended by [`cancel_hold_of`].
pub async fn cancel_hold(conn: &mut PgConnection, code: Uuid, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE code_redemptions SET status = 'canceled', held_until = NULL
         WHERE code_id = $1 AND account_id = $2 AND status = 'pending'
           AND provider_transaction_id IS NULL",
    )
    .bind(code)
    .bind(account)
    .execute(conn)
    .await?;
    Ok(())
}

/// A hold whose time is up while its checkout may still be open at the provider.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct LapsedHold {
    pub code_id: Uuid,
    pub account_id: Uuid,
    pub provider: String,
    pub checkout_id: String,
    /// Whether the trial was promised to renew.
    pub auto_renew: Option<bool>,
}

/// Up to `limit` holds that ran out, redeemed within the last four days, whose Stripe checkout is
/// still to be closed, the newest hold first: ones that were finished or fail to close come again,
/// and by their start they never get ahead of newer ones.
pub async fn lapsed_holds(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<LapsedHold>> {
    Ok(sqlx::query_as(
        "SELECT r.code_id, r.account_id, p.provider, p.checkout_id, p.auto_renew
           FROM code_redemptions r
           JOIN polar_subscriptions p ON p.checkout_id = r.provider_transaction_id
          WHERE r.status = 'pending'
            AND r.held_until <= now() AND r.redeemed_at > now() - interval '4 days'
            AND p.provider = 'stripe' AND p.status = 'pending' AND p.polar_subscription_id IS NULL
          ORDER BY r.redeemed_at DESC
          LIMIT $1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The code's trial of a Stripe checkout no webhook has told about yet. Found without its code, which
/// may have been deleted.
pub async fn unconfirmed_trial(
    conn: &mut PgConnection,
    checkout_id: &str,
) -> DbResult<Option<LapsedHold>> {
    Ok(sqlx::query_as(
        "SELECT trial_code_id AS code_id, account_id, provider, checkout_id, auto_renew
           FROM polar_subscriptions
          WHERE checkout_id = $1 AND provider = 'stripe' AND status = 'pending'
            AND polar_subscription_id IS NULL AND trial_code_id IS NOT NULL",
    )
    .bind(checkout_id)
    .fetch_optional(conn)
    .await?)
}

/// [`cancel_hold`] for the hold of one checkout: a newer hold of the same account on the code is
/// left alone. False when no pending hold has this checkout.
pub async fn cancel_hold_of(conn: &mut PgConnection, checkout_id: &str) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE code_redemptions SET status = 'canceled', held_until = NULL
         WHERE provider_transaction_id = $1 AND status = 'pending'",
    )
    .bind(checkout_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Keeps the pending hold of a checkout until `until` at least: it was finished and the
/// provider's webhook is late. Never past four days from the hold's start, so a webhook that
/// never comes frees the code in the end. False when no pending hold has this checkout.
pub async fn extend_hold_of(
    conn: &mut PgConnection,
    checkout_id: &str,
    until: DateTime<Utc>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE code_redemptions
            SET held_until = greatest(held_until, least($2, redeemed_at + interval '4 days'))
         WHERE provider_transaction_id = $1 AND status = 'pending'",
    )
    .bind(checkout_id)
    .bind(until)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The account and checkout of every pending Stripe hold on a batch's codes, or on one of them:
/// what to close when staff turn them off.
pub async fn open_checkouts_of(
    conn: &mut PgConnection,
    batch_id: Uuid,
    code_id: Option<Uuid>,
) -> DbResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT r.account_id, p.checkout_id
           FROM redeem_codes c
           JOIN code_redemptions r ON r.code_id = c.id AND r.status = 'pending'
           JOIN polar_subscriptions p ON p.checkout_id = r.provider_transaction_id
          WHERE c.batch_id = $1 AND ($2::uuid IS NULL OR c.id = $2)
            AND p.provider = 'stripe' AND p.status = 'pending' AND p.polar_subscription_id IS NULL
          ORDER BY c.id, r.account_id",
    )
    .bind(batch_id)
    .bind(code_id)
    .fetch_all(conn)
    .await?)
}

/// One use of a batch's codes, for staff.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct BatchRedemption {
    pub code_id: Uuid,
    pub hint: String,
    pub account_id: Uuid,
    pub status: String,
    pub held_until: Option<DateTime<Utc>>,
    pub redeemed_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Who used a batch's codes, newest first, with the total. Holds that ran out or were cancelled
/// are left out.
pub async fn batch_redemptions(
    conn: &mut PgConnection,
    batch: Uuid,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<BatchRedemption>, i64)> {
    const LISTED: &str = concat!(
        "c.batch_id = $1 AND (r.status = 'done' OR (",
        live_hold!(),
        "))"
    );
    let rows = sqlx::query_as(&format!(
        "SELECT r.code_id, c.hint, r.account_id, r.status, r.held_until, r.redeemed_at, r.completed_at
           FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id
          WHERE {LISTED}
          ORDER BY coalesce(r.completed_at, r.redeemed_at) DESC, r.code_id, r.account_id
          LIMIT $2 OFFSET $3"
    ))
    .bind(batch)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM code_redemptions r JOIN redeem_codes c ON c.id = r.code_id WHERE {LISTED}"
    ))
    .bind(batch)
    .fetch_one(conn)
    .await?;
    Ok((rows, total))
}

/// A code an account redeemed, for its data export (never the code or its hash).
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Redemption {
    pub code_id: Uuid,
    pub batch_id: Uuid,
    pub batch_name: String,
    pub redeemed_at: DateTime<Utc>,
}

/// Every code an account redeemed, oldest first.
pub async fn redemptions_of(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Redemption>> {
    Ok(sqlx::query_as(
        "SELECT r.code_id, c.batch_id, b.name AS batch_name, r.redeemed_at
           FROM code_redemptions r
           JOIN redeem_codes c ON c.id = r.code_id
           JOIN code_batches b ON b.id = c.batch_id
          WHERE r.account_id = $1 AND r.status = 'done'
          ORDER BY r.redeemed_at, r.code_id",
    )
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Seconds `key` is still locked out for (at least 1): it has `max` or more failures inside the
/// window that began at its first one.
pub async fn lockout_left(
    conn: &mut PgConnection,
    key: &str,
    max: i32,
    window_secs: i64,
) -> DbResult<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT greatest(ceil(extract(epoch FROM window_start + $3 * interval '1 second' - now())), 1)::bigint
           FROM redeem_failures
          WHERE key = $1 AND failures >= $2 AND window_start + $3 * interval '1 second' > now()",
    )
    .bind(key)
    .bind(max)
    .bind(window_secs)
    .fetch_optional(conn)
    .await?)
}

/// Counts one wrong code for `key` and returns how many its window holds now; a window that has
/// run out starts over at one. Rows past their window are deleted here, so the table stays small.
pub async fn record_failure(conn: &mut PgConnection, key: &str, window_secs: i64) -> DbResult<i32> {
    let failures = sqlx::query_scalar(
        "INSERT INTO redeem_failures (key, failures, window_start) VALUES ($1, 1, now())
         ON CONFLICT (key) DO UPDATE
            SET failures = CASE WHEN redeem_failures.window_start + $2 * interval '1 second' <= now()
                                THEN 1 ELSE redeem_failures.failures + 1 END,
                window_start = CASE WHEN redeem_failures.window_start + $2 * interval '1 second' <= now()
                                    THEN now() ELSE redeem_failures.window_start END
         RETURNING failures",
    )
    .bind(key)
    .bind(window_secs)
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM redeem_failures WHERE window_start + $1 * interval '1 second' <= now()",
    )
    .bind(window_secs)
    .execute(conn)
    .await?;
    Ok(failures)
}

/// Takes one count of `key` back (its code exists). The last one goes with its row, so the next
/// wrong code starts a window of its own.
pub async fn forget_failure(conn: &mut PgConnection, key: &str) -> DbResult<()> {
    let gone = sqlx::query("DELETE FROM redeem_failures WHERE key = $1 AND failures = 1")
        .bind(key)
        .execute(&mut *conn)
        .await?;
    if gone.rows_affected() == 0 {
        sqlx::query(
            "UPDATE redeem_failures SET failures = failures - 1 WHERE key = $1 AND failures > 1",
        )
        .bind(key)
        .execute(conn)
        .await?;
    }
    Ok(())
}
