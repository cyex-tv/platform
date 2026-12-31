//! Site statistics (ADR 0072): daily totals for the staff statistics page, rolled up by the worker
//! from the timestamped tables, the emotes the most channels show, and the anonymous daily
//! visitor count. Days are Berlin calendar days.
//!
//! Two kinds of number are kept per day in `daily_stats`:
//! - **flows**, things that happened that day (new accounts, uploads, set adds), recounted for
//!   yesterday and today on every run, cheaply: each source is read from its time index or, for
//!   tables with ULID keys, from the key range of the day;
//! - **stocks**, how many there are (accounts, live emotes, slots in sets), read about hourly and
//!   kept as that day's value.
//!
//! The first run backfills every day since the first account from the same tables. A stock's
//! history then counts the rows that still exist by the day they were made (what was deleted
//! since is not in it), and set removals start with the week of set changes still kept.
//! Signed-in accounts per day and visitors only exist from the first run on.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use sqlx::{Connection, PgConnection};
use ulid::Ulid;
use uuid::Uuid;

use crate::error::DbResult;

/// The zone days are counted in.
pub const ZONE: &str = "Europe/Berlin";

/// Signed-in accounts seen on the website that day (site sessions).
pub const ACTIVE_ACCOUNTS: &str = "active_accounts";
/// A stock's value is read again when today's is older than this.
pub const STOCKS_EVERY: Duration = Duration::minutes(55);
/// How many emotes `emote_use_ranks` keeps.
pub const RANKS_KEPT: i64 = 20;

fn berlin() -> jiff::tz::TimeZone {
    // The bundled time zone database always has it.
    jiff::tz::TimeZone::get(ZONE).unwrap_or(jiff::tz::TimeZone::UTC)
}

fn to_jiff(at: DateTime<Utc>) -> jiff::Timestamp {
    jiff::Timestamp::from_second(at.timestamp()).unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

/// The Berlin calendar day `at` falls in.
pub fn berlin_day(at: DateTime<Utc>) -> NaiveDate {
    let date = to_jiff(at).to_zoned(berlin()).date();
    NaiveDate::from_ymd_opt(
        i32::from(date.year()),
        u32::try_from(date.month()).unwrap_or(1),
        u32::try_from(date.day()).unwrap_or(1),
    )
    .unwrap_or_default()
}

/// The instant Berlin day `day` starts (midnight there; 23:00 or 22:00 UTC the day before).
pub fn berlin_day_start(day: NaiveDate) -> DateTime<Utc> {
    use chrono::Datelike;
    let start = i16::try_from(day.year())
        .ok()
        .and_then(|y| {
            jiff::civil::Date::new(
                y,
                i8::try_from(day.month()).ok()?,
                i8::try_from(day.day()).ok()?,
            )
            .ok()
        })
        .and_then(|d| d.to_zoned(berlin()).ok())
        .map(|z| z.timestamp().as_second());
    start
        .and_then(|s| DateTime::from_timestamp(s, 0))
        .unwrap_or_default()
}

/// The lowest ULID key made at `at` or later, so a time range reads a table's primary key.
pub fn key_floor(at: DateTime<Utc>) -> Uuid {
    let ms = u64::try_from(at.timestamp_millis()).unwrap_or(0);
    Ulid::from_parts(ms, 0).into()
}

/// A number that happened on a day, from one table: `key` and `value` are SQL expressions over
/// `table`, the day is the Berlin day of `at`.
struct Flow {
    key: &'static str,
    at: &'static str,
    table: &'static str,
    filter: &'static str,
    value: &'static str,
    /// The table's key is a ULID made with the row, so the range also reads its primary key.
    ulid_key: bool,
}

const COUNT: &str = "count(*)";

const FLOWS: &[Flow] = &[
    Flow {
        key: "'accounts_new'",
        at: "created_at",
        table: "accounts",
        filter: "",
        value: COUNT,
        ulid_key: true,
    },
    // Twitch, Kick and Discord connections linked (a new account links its first one).
    Flow {
        key: "'links_' || platform",
        at: "linked_at",
        table: "identities",
        filter: "",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'emotes_uploaded'",
        at: "created_at",
        table: "emotes",
        filter: "",
        value: COUNT,
        ulid_key: true,
    },
    Flow {
        key: "'emotes_imported'",
        at: "created_at",
        table: "emotes",
        filter: "AND imported_from IS NOT NULL",
        value: COUNT,
        ulid_key: true,
    },
    // Review decisions, as audited: a denied public listing is not an approval (ADR 0113).
    Flow {
        key: "CASE WHEN action = 'emote.rejected' OR after_json ->> 'public_listing' = 'denied'
                   THEN 'emotes_rejected' ELSE 'emotes_approved' END",
        at: "created_at",
        table: "audit_log",
        filter: "AND action IN ('emote.approved', 'emote.rejected')",
        value: COUNT,
        ulid_key: false,
    },
    // Emotes put in and taken out of any set (the set change log keeps a week).
    Flow {
        key: "CASE kind WHEN 'added' THEN 'set_adds' ELSE 'set_removes' END",
        at: "changed_at",
        table: "emote_set_changes",
        filter: "AND kind IN ('added', 'removed')",
        value: COUNT,
        ulid_key: false,
    },
    // Channels that added or removed an emote (the trending buckets, ADR 0004).
    Flow {
        key: "'channel_adds'",
        at: "hour",
        table: "emote_channel_adds",
        filter: "",
        value: "sum(adds)",
        ulid_key: false,
    },
    Flow {
        key: "'channel_removes'",
        at: "hour",
        table: "emote_channel_adds",
        filter: "",
        value: "sum(removes)",
        ulid_key: false,
    },
    Flow {
        key: "'channels_new'",
        at: "created_at",
        table: "channels",
        filter: "",
        value: COUNT,
        ulid_key: true,
    },
    Flow {
        key: "'sets_new'",
        at: "created_at",
        table: "emote_sets",
        filter: "AND kind <> 'global'",
        value: COUNT,
        ulid_key: true,
    },
    Flow {
        key: "'reports_new'",
        at: "created_at",
        table: "reports",
        filter: "",
        value: COUNT,
        ulid_key: true,
    },
    // Platforms (ADR 0072, amendment 2026/12/22).
    Flow {
        key: "'channels_new_' || platform",
        at: "created_at",
        table: "channels",
        filter: "",
        value: COUNT,
        ulid_key: true,
    },
    // Review: minutes from upload to a person's verdict, median and 90th percentile, of the
    // emotes reviewed that day (the verdict that stands: a re-review replaces it). Read from
    // `emotes_reviewed`.
    Flow {
        key: "'review_median_min'",
        at: "reviewed_at",
        table: "emotes",
        filter: "AND reviewed_by IS NOT NULL",
        value: "greatest(percentile_cont(0.5) WITHIN GROUP (ORDER BY extract(epoch FROM reviewed_at - created_at)) / 60, 0)",
        ulid_key: false,
    },
    Flow {
        key: "'review_p90_min'",
        at: "reviewed_at",
        table: "emotes",
        filter: "AND reviewed_by IS NOT NULL",
        value: "greatest(percentile_cont(0.9) WITHIN GROUP (ORDER BY extract(epoch FROM reviewed_at - created_at)) / 60, 0)",
        ulid_key: false,
    },
    // Uploads whose processing failed for good (`jobs_failed_updated`).
    Flow {
        key: "'uploads_failed'",
        at: "updated_at",
        table: "jobs",
        filter: "AND state = 'failed' AND kind = 'emote.transcode'",
        value: COUNT,
        ulid_key: false,
    },
    // Subscriptions, from Polar's payments (ADR 0049): a payment that opens a subscription, a
    // later one, and the first paid one of a free trial's subscription.
    Flow {
        key: "'subs_new'",
        at: "paid_at",
        table: "polar_subscription_payments",
        filter: "AND billing_reason = 'subscription_create' AND granted AND amount_cents > 0",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'subs_renewed'",
        at: "paid_at",
        table: "polar_subscription_payments",
        filter: "AND billing_reason = 'subscription_cycle' AND granted AND amount_cents > 0
                 AND EXISTS (SELECT 1 FROM polar_subscription_payments e
                              WHERE e.polar_subscription_id = polar_subscription_payments.polar_subscription_id
                                AND e.amount_cents > 0
                                AND e.paid_at < polar_subscription_payments.paid_at)",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'trials_converted'",
        at: "paid_at",
        table: "polar_subscription_payments",
        filter: "AND granted AND amount_cents > 0
                 AND NOT EXISTS (SELECT 1 FROM polar_subscription_payments e
                                  WHERE e.polar_subscription_id = polar_subscription_payments.polar_subscription_id
                                    AND e.amount_cents > 0
                                    AND e.paid_at < polar_subscription_payments.paid_at)
                 AND EXISTS (SELECT 1 FROM polar_subscriptions s
                              WHERE s.polar_subscription_id = polar_subscription_payments.polar_subscription_id
                                AND (s.trial_code_id IS NOT NULL OR s.campaign_id IS NOT NULL))",
        value: COUNT,
        ulid_key: false,
    },
    // Free trials (a code's or a campaign's checkout) Polar has started.
    Flow {
        key: "'trials_started'",
        at: "created_at",
        table: "polar_subscriptions",
        filter: "AND (trial_code_id IS NOT NULL OR campaign_id IS NOT NULL) AND status <> 'pending'",
        value: COUNT,
        ulid_key: true,
    },
    // Accounts whose subscription access ended with no period after it (`account_subscriptions_ends`).
    Flow {
        key: "'subs_ended'",
        at: "ends_at",
        table: "account_subscriptions",
        filter: "AND ends_at <= now() AND revoked_at IS NULL
                 AND NOT EXISTS (SELECT 1 FROM account_subscriptions n
                                  WHERE n.account_id = account_subscriptions.account_id
                                    AND n.revoked_at IS NULL
                                    AND n.ends_at > account_subscriptions.ends_at)",
        value: "count(DISTINCT account_id)",
        ulid_key: false,
    },
    Flow {
        key: "'gifts_paid'",
        at: "paid_at",
        table: "subscription_gifts",
        filter: "",
        value: COUNT,
        ulid_key: false,
    },
    // Money (read only with `shop.orders`): shop orders paid, refunded ones included, and
    // subscription payments, in the smallest unit of each currency.
    Flow {
        key: "'orders_paid'",
        at: "paid_at",
        table: "shop_orders",
        filter: "AND status IN ('paid', 'refunded')",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'revenue_' || lower(coalesce(paid_currency, currency))",
        at: "paid_at",
        table: "shop_orders",
        filter: "AND status IN ('paid', 'refunded') AND coalesce(paid_currency, currency) ~ '^[A-Z]{3}$'",
        value: "sum(coalesce(paid_total_cents, amount_cents))",
        ulid_key: false,
    },
    Flow {
        key: "'subscription_payments'",
        at: "paid_at",
        table: "polar_subscription_payments",
        filter: "",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'revenue_' || lower(currency)",
        at: "paid_at",
        table: "polar_subscription_payments",
        filter: "AND currency ~ '^[A-Z]{3}$'",
        value: "sum(amount_cents)",
        ulid_key: false,
    },
];

/// Flows over rows that are pruned soon after (a webhook keeps its latest 50 deliveries, a
/// sign-in code goes with its expiry): a recount never lowers what an earlier one counted.
const MONOTONE_FLOWS: &[Flow] = &[
    Flow {
        key: "'app_sign_ins'",
        at: "used_at",
        table: "app_auth_codes",
        filter: "",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'webhook_deliveries'",
        at: "created_at",
        table: "webhook_deliveries",
        filter: "",
        value: COUNT,
        ulid_key: false,
    },
    Flow {
        key: "'webhook_failures'",
        at: "created_at",
        table: "webhook_deliveries",
        filter: "AND state = 'failed'",
        value: COUNT,
        ulid_key: false,
    },
];

/// Stocks that only exist as of now (no history to backfill), each a query of `(key, count)`
/// rows, read with the hourly stocks and kept as today's value.
const NOW_STOCKS: &[&str] = &[
    // Emotes waiting for review (`emotes_state`).
    "SELECT 'stock_queue_pending', count(*)::bigint FROM emotes
      WHERE state = 'pending' AND deleted_at IS NULL",
    // Accounts with a running subscription period (ADR 0049).
    "SELECT 'stock_subscribers', count(DISTINCT account_id)::bigint FROM account_subscriptions
      WHERE revoked_at IS NULL AND starts_at <= now() AND ends_at > now()",
    "SELECT 'stock_api_keys', count(*)::bigint FROM api_keys",
    "SELECT 'stock_api_keys_used', count(*)::bigint FROM api_keys
      WHERE last_used_at >= now() - interval '30 days'",
    "SELECT 'stock_channels_' || platform, count(*)::bigint FROM channels GROUP BY platform",
    // Channels that changed their emotes in 30 days: switched the active set, or put an emote in
    // the one they show (`emote_set_members_set_newest`).
    "SELECT 'stock_active_channels_' || c.platform, count(*)::bigint FROM channels c
      WHERE c.updated_at >= now() - interval '30 days'
         OR EXISTS (SELECT 1 FROM emote_set_members m
                     WHERE m.set_id = c.active_set_id AND m.added_at >= now() - interval '30 days')
      GROUP BY c.platform",
];

/// A count of what exists now: `key` over `source`; its backfill counts the same rows by the
/// Berlin day of `at`.
struct Stock {
    key: &'static str,
    at: &'static str,
    source: &'static str,
}

const STOCKS: &[Stock] = &[
    Stock {
        key: "'accounts_total'",
        at: "created_at",
        source: "accounts WHERE deleted_at IS NULL",
    },
    Stock {
        key: "'emotes_live'",
        at: "created_at",
        source: "emotes WHERE state = 'approved' AND deleted_at IS NULL AND merged_into IS NULL",
    },
    Stock {
        key: "'channels_total'",
        at: "created_at",
        source: "channels",
    },
    Stock {
        key: "'sets_total'",
        at: "created_at",
        source: "emote_sets WHERE kind <> 'global'",
    },
    // Slots in use across every set (ADR 0071: one emote may hold several in a set).
    Stock {
        key: "'slots_total'",
        at: "added_at",
        source: "emote_set_members",
    },
    Stock {
        key: "'identities_' || platform",
        at: "linked_at",
        source: "identities",
    },
];

/// The key a backfill is known by: once it has a row, history is in.
const BACKFILL_MARK: &str = "accounts_total";
/// Keys a flow recount never deletes: stocks, and what is counted or sampled by other means.
const KEPT_KEYS: &[&str] = &[
    ACTIVE_ACCOUNTS,
    "accounts_total",
    "emotes_live",
    "channels_total",
    "sets_total",
    "slots_total",
    "returns_since",
    "app_sign_ins",
    "webhook_deliveries",
    "webhook_failures",
];
/// The same, by `LIKE` pattern: connection totals, hourly stocks, the API's in-memory counters
/// and the cohorts of new accounts (recounted for 31 days after the day, by `refresh_cohorts`).
const KEPT_PATTERNS: &[&str] = &["identities\\_%", "stock\\_%", "live\\_%", "cohort\\_%"];
/// Days a cohort is recounted for after the accounts were made (the longest return window, 30
/// days, and the day itself).
const COHORT_DAYS: i64 = 30;
/// Zero-result searches are kept this long.
pub const MISSES_KEPT_DAYS: i64 = 90;
/// Distinct search texts kept per day: past it only texts already there are counted.
pub const MISSES_PER_DAY: i64 = 5_000;

fn day_expr(at: &str) -> String {
    format!("({at} AT TIME ZONE '{ZONE}')::date")
}

fn flow_sql(flow: &Flow) -> String {
    let floor = if flow.ulid_key { "AND id >= $2" } else { "" };
    format!(
        "SELECT {day} AS day, {key} AS key, ({value})::bigint AS n
         FROM {table}
         WHERE {at} >= $1 {floor} {filter}
         GROUP BY 1, 2",
        day = day_expr(flow.at),
        key = flow.key,
        value = flow.value,
        table = flow.table,
        at = flow.at,
        filter = flow.filter,
    )
}

fn stock_now_sql(stock: &Stock) -> String {
    format!(
        "SELECT {key} AS key, count(*)::bigint AS n FROM {source} GROUP BY 1",
        key = stock.key,
        source = stock.source
    )
}

fn stock_by_day_sql(stock: &Stock) -> String {
    format!(
        "SELECT {day} AS day, {key} AS key, count(*)::bigint AS n FROM {source} GROUP BY 1, 2",
        day = day_expr(stock.at),
        key = stock.key,
        source = stock.source
    )
}

type DayKey = (NaiveDate, String);

/// Every flow from `from` (a Berlin day) on, summed per day and key.
async fn flows_since(conn: &mut PgConnection, from: NaiveDate) -> DbResult<HashMap<DayKey, i64>> {
    flows_of(conn, from, FLOWS).await
}

async fn flows_of(
    conn: &mut PgConnection,
    from: NaiveDate,
    list: &[Flow],
) -> DbResult<HashMap<DayKey, i64>> {
    let start = berlin_day_start(from);
    // A row's key is made just before it is written; an hour covers any clock skew.
    let floor = key_floor(start - Duration::hours(1));
    let mut out: HashMap<DayKey, i64> = HashMap::new();
    for flow in list {
        let sql = flow_sql(flow);
        let mut query = sqlx::query_as::<_, (NaiveDate, String, Option<i64>)>(&sql).bind(start);
        if flow.ulid_key {
            query = query.bind(floor);
        }
        for (day, key, n) in query.fetch_all(&mut *conn).await? {
            *out.entry((day, key)).or_default() += n.unwrap_or(0);
        }
    }
    Ok(out)
}

/// What happened in the last runs: days written and whether history was backfilled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rollup {
    /// False when another worker held the lock: nothing was done.
    pub ran: bool,
    pub backfilled: bool,
    pub stocks: bool,
}

/// Recounts the flows of yesterday and today, samples today's signed-in accounts, reads the
/// stocks when today's are older than [`STOCKS_EVERY`] (and refreshes the emote ranks with them),
/// and drops the visitor salts and marks of past days. The first run backfills every day since
/// the first account. Two workers never run it at once; running it twice gives the same table.
pub async fn rollup(conn: &mut PgConnection, now: DateTime<Utc>) -> DbResult<Rollup> {
    let today = berlin_day(now);
    let mut tx = conn.begin().await?;
    let locked: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended('daily_stats', 0))")
            .fetch_one(&mut *tx)
            .await?;
    if !locked {
        return Ok(Rollup::default());
    }
    let backfilled: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM daily_stats WHERE key = $1)")
            .bind(BACKFILL_MARK)
            .fetch_one(&mut *tx)
            .await?;
    let mut done = Rollup {
        ran: true,
        ..Rollup::default()
    };
    let from = if backfilled {
        today.pred_opt().unwrap_or(today)
    } else {
        done.backfilled = true;
        first_day(&mut tx).await?.unwrap_or(today).min(today)
    };

    // Flows: recount every day from `from`, replacing what was there.
    let mut flows = flows_since(&mut tx, from).await?;
    if done.backfilled {
        backfill_set_adds(&mut tx, from, &mut flows).await?;
    }
    sqlx::query(
        "DELETE FROM daily_stats
         WHERE day >= $1 AND NOT (key = ANY($2)) AND NOT (key LIKE ANY($3))",
    )
    .bind(from)
    .bind(KEPT_KEYS)
    .bind(KEPT_PATTERNS)
    .execute(&mut *tx)
    .await?;
    write(
        &mut tx,
        flows.into_iter().filter(|((day, _), _)| *day <= today),
    )
    .await?;
    let monotone = flows_of(&mut tx, from, MONOTONE_FLOWS).await?;
    write_max(
        &mut tx,
        monotone.into_iter().filter(|((day, _), _)| *day <= today),
    )
    .await?;

    // Stocks: the backfill by creation day, then today's live count when it is due.
    if done.backfilled {
        backfill_stocks(&mut tx, from, today).await?;
    }
    let fresh: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM daily_stats WHERE day = $1 AND key = $2 AND updated_at > $3)",
    )
    .bind(today)
    .bind(BACKFILL_MARK)
    .bind(now - STOCKS_EVERY)
    .fetch_one(&mut *tx)
    .await?;
    if done.backfilled || !fresh {
        let mut values = Vec::new();
        for stock in STOCKS {
            let rows: Vec<(String, i64)> = sqlx::query_as(&stock_now_sql(stock))
                .fetch_all(&mut *tx)
                .await?;
            values.extend(rows.into_iter().map(|(key, n)| ((today, key), n)));
        }
        for sql in NOW_STOCKS {
            let rows: Vec<(String, i64)> = sqlx::query_as(sql).fetch_all(&mut *tx).await?;
            values.extend(rows.into_iter().map(|(key, n)| ((today, key), n)));
        }
        write(&mut tx, values.into_iter()).await?;
        refresh_ranks(&mut tx).await?;
        refresh_cosmetic_ranks(&mut tx).await?;
        refresh_cohorts(&mut tx, today).await?;
        done.stocks = true;
    }

    sample_active(&mut tx, today).await?;
    forget_visitors_before(&mut tx, today).await?;
    forget_misses_before(&mut tx, today - Duration::days(MISSES_KEPT_DAYS)).await?;
    tx.commit().await?;
    Ok(done)
}

/// The first day anything was made: the first account or emote.
async fn first_day(conn: &mut PgConnection) -> DbResult<Option<NaiveDate>> {
    let first: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT least((SELECT min(created_at) FROM accounts), (SELECT min(created_at) FROM emotes))",
    )
    .fetch_one(conn)
    .await?;
    Ok(first.map(berlin_day))
}

/// Set adds before the set change log's first full day come from the slots still in sets.
async fn backfill_set_adds(
    conn: &mut PgConnection,
    from: NaiveDate,
    flows: &mut HashMap<DayKey, i64>,
) -> DbResult<()> {
    let first_change: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT min(changed_at) FROM emote_set_changes")
            .fetch_one(&mut *conn)
            .await?;
    // The log's first day may be cut; its next day is whole.
    let until = match first_change {
        Some(at) => berlin_day_start(berlin_day(at).succ_opt().unwrap_or(berlin_day(at))),
        // No log yet: every add comes from the slots.
        None => DateTime::from_timestamp(253_402_300_799, 0).unwrap_or_default(),
    };
    flows.retain(|(day, key), _| {
        !(key == "set_adds" || key == "set_removes") || berlin_day_start(*day) >= until
    });
    let rows: Vec<(NaiveDate, i64)> = sqlx::query_as(&format!(
        "SELECT {} AS day, count(*)::bigint FROM emote_set_members
         WHERE added_at >= $1 AND added_at < $2 GROUP BY 1",
        day_expr("added_at")
    ))
    .bind(berlin_day_start(from))
    .bind(until)
    .fetch_all(&mut *conn)
    .await?;
    for (day, n) in rows {
        *flows.entry((day, "set_adds".to_owned())).or_default() += n;
    }
    Ok(())
}

/// Each stock on every day from `from` to `today`: the rows that exist now, made by then.
async fn backfill_stocks(
    conn: &mut PgConnection,
    from: NaiveDate,
    today: NaiveDate,
) -> DbResult<()> {
    let mut made: BTreeMap<String, BTreeMap<NaiveDate, i64>> = BTreeMap::new();
    for stock in STOCKS {
        let rows: Vec<(NaiveDate, String, i64)> = sqlx::query_as(&stock_by_day_sql(stock))
            .fetch_all(&mut *conn)
            .await?;
        for (day, key, n) in rows {
            *made.entry(key).or_default().entry(day).or_default() += n;
        }
    }
    let mut values = Vec::new();
    for (key, by_day) in made {
        values.extend(
            running_totals(&by_day, from, today)
                .into_iter()
                .map(|(day, n)| ((day, key.clone()), n)),
        );
    }
    write(conn, values.into_iter()).await
}

/// The running total of `by_day` on every day from `from` to `to`, counting days before `from`.
pub fn running_totals(
    by_day: &BTreeMap<NaiveDate, i64>,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<(NaiveDate, i64)> {
    let mut total: i64 = by_day.range(..from).map(|(_, n)| n).sum();
    let mut out = Vec::new();
    let mut day = from;
    while day <= to {
        total += by_day.get(&day).copied().unwrap_or(0);
        out.push((day, total));
        match day.succ_opt() {
            Some(next) => day = next,
            None => break,
        }
    }
    out
}

/// Upserts values, in batches.
async fn write(
    conn: &mut PgConnection,
    values: impl Iterator<Item = (DayKey, i64)>,
) -> DbResult<()> {
    let values: Vec<(DayKey, i64)> = values.collect();
    for chunk in values.chunks(5_000) {
        let days: Vec<NaiveDate> = chunk.iter().map(|((d, _), _)| *d).collect();
        let keys: Vec<&str> = chunk.iter().map(|((_, k), _)| k.as_str()).collect();
        let ns: Vec<i64> = chunk.iter().map(|(_, n)| *n).collect();
        sqlx::query(
            "INSERT INTO daily_stats (day, key, value)
             SELECT * FROM unnest($1::date[], $2::text[], $3::bigint[])
             ON CONFLICT (day, key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
        )
        .bind(&days)
        .bind(&keys)
        .bind(&ns)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Today's signed-in accounts on the website: site sessions used since midnight. Only ever goes
/// up within a day (a signed-out session leaves the table, not the count). A session's use is
/// written at most hourly, so the last hour of a day may count on the next one.
async fn sample_active(conn: &mut PgConnection, today: NaiveDate) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO daily_stats (day, key, value)
         SELECT $1, $2, count(DISTINCT account_id) FROM sessions
          WHERE kind = 'site' AND last_seen_at >= $3
         ON CONFLICT (day, key) DO UPDATE
            SET value = greatest(daily_stats.value, EXCLUDED.value), updated_at = now()",
    )
    .bind(today)
    .bind(ACTIVE_ACCOUNTS)
    .bind(berlin_day_start(today))
    .execute(conn)
    .await?;
    Ok(())
}

/// Ranks the emotes the most channels show (the stored channel counts), with the sets each is in.
async fn refresh_ranks(conn: &mut PgConnection) -> DbResult<()> {
    sqlx::query("DELETE FROM emote_use_ranks")
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO emote_use_ranks (rank, emote_id, channels, sets)
         SELECT (row_number() OVER (ORDER BY e.channel_count DESC, e.id))::smallint, e.id,
                e.channel_count,
                (SELECT count(DISTINCT m.set_id) FROM emote_set_members m
                  WHERE m.emote_id = e.id)::integer
           FROM (SELECT id, channel_count FROM emotes
                  WHERE deleted_at IS NULL AND merged_into IS NULL AND channel_count > 0
                  ORDER BY channel_count DESC, id LIMIT $1) e",
    )
    .bind(RANKS_KEPT)
    .execute(conn)
    .await?;
    Ok(())
}

/// Like [`write`], but a value never goes down: for counts over rows that are pruned.
async fn write_max(
    conn: &mut PgConnection,
    values: impl Iterator<Item = (DayKey, i64)>,
) -> DbResult<()> {
    let values: Vec<(DayKey, i64)> = values.collect();
    for chunk in values.chunks(5_000) {
        let days: Vec<NaiveDate> = chunk.iter().map(|((d, _), _)| *d).collect();
        let keys: Vec<&str> = chunk.iter().map(|((_, k), _)| k.as_str()).collect();
        let ns: Vec<i64> = chunk.iter().map(|(_, n)| *n).collect();
        sqlx::query(
            "INSERT INTO daily_stats (day, key, value)
             SELECT * FROM unnest($1::date[], $2::text[], $3::bigint[])
             ON CONFLICT (day, key) DO UPDATE
                SET value = greatest(daily_stats.value, EXCLUDED.value), updated_at = now()",
        )
        .bind(&days)
        .bind(&keys)
        .bind(&ns)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The new-user funnel: for every Berlin day an account was made in the last [`COHORT_DAYS`]
/// (every day since the first account when none was counted yet), how many accounts were made
/// and, as they stand now, how many own a channel, have put an emote in a set of their own, and
/// came back (`accounts.first_return_at`) on a Berlin day within 7 and 30 after the day they were
/// made. Reads the accounts by their ULID key range, and the other tables by account.
pub async fn refresh_cohorts(conn: &mut PgConnection, today: NaiveDate) -> DbResult<()> {
    let counted: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM daily_stats WHERE key = 'cohort_size')")
            .fetch_one(&mut *conn)
            .await?;
    let from = if counted {
        today - Duration::days(COHORT_DAYS)
    } else {
        first_day(conn).await?.unwrap_or(today).min(today)
    };
    let start = berlin_day_start(from);
    let rows: Vec<(NaiveDate, i64, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT d.day, count(*)::bigint,
                (count(*) FILTER (WHERE EXISTS
                    (SELECT 1 FROM channels c WHERE c.account_id = d.id)))::bigint,
                (count(*) FILTER (WHERE EXISTS
                    (SELECT 1 FROM emote_sets s JOIN emote_set_members m ON m.set_id = s.id
                      WHERE s.owner_account_id = d.id AND s.kind <> 'global')))::bigint,
                (count(*) FILTER (WHERE {back} <= d.day + 7))::bigint,
                (count(*) FILTER (WHERE {back} <= d.day + 30))::bigint
           FROM (SELECT id, first_return_at, {made} AS day FROM accounts
                  WHERE created_at >= $1 AND id >= $2 AND deleted_at IS NULL) d
          GROUP BY d.day",
        back = format!("({} )", day_expr("d.first_return_at")),
        made = day_expr("created_at"),
    ))
    .bind(start)
    .bind(key_floor(start - Duration::hours(1)))
    .fetch_all(&mut *conn)
    .await?;
    let mut values = Vec::new();
    for (day, size, linked, emoted, back7, back30) in rows {
        for (key, n) in [
            ("cohort_size", size),
            ("cohort_linked", linked),
            ("cohort_emoted", emoted),
            ("cohort_back7", back7),
            ("cohort_back30", back30),
        ] {
            values.push(((day, key.to_owned()), n));
        }
    }
    write(conn, values.into_iter()).await
}

/// The ten badges and ten paints the most accounts show now, with how many own each (read from
/// the partial indexes on `cosmetic_selections` and the entitlement tables' cosmetic indexes).
async fn refresh_cosmetic_ranks(conn: &mut PgConnection) -> DbResult<()> {
    sqlx::query("DELETE FROM cosmetic_use_ranks")
        .execute(&mut *conn)
        .await?;
    for (kind, selected, items, owned) in [
        ("badge", "badge_id", "badges", "badge_entitlements"),
        ("paint", "paint_id", "paints", "paint_entitlements"),
    ] {
        let owned_col = selected;
        sqlx::query(&format!(
            "INSERT INTO cosmetic_use_ranks (kind, rank, cosmetic_id, name, shown, owned)
             SELECT $1, (row_number() OVER (ORDER BY t.shown DESC, t.id))::smallint, t.id, i.name,
                    t.shown::integer,
                    (SELECT count(*) FROM {owned} o WHERE o.{owned_col} = t.id)::integer
               FROM (SELECT {selected} AS id, count(*) AS shown FROM cosmetic_selections
                      WHERE {selected} IS NOT NULL GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 10) t
               JOIN {items} i ON i.id = t.id"
        ))
        .bind(kind)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The ranked badges and paints of one kind (`badge` or `paint`): id, name, accounts showing it,
/// accounts owning it.
pub async fn cosmetic_ranks(
    conn: &mut PgConnection,
    kind: &str,
) -> DbResult<Vec<(Uuid, String, i32, i32)>> {
    Ok(sqlx::query_as(
        "SELECT cosmetic_id, name, shown, owned FROM cosmetic_use_ranks WHERE kind = $1 ORDER BY rank",
    )
    .bind(kind)
    .fetch_all(conn)
    .await?)
}

// Counters the API keeps in memory and writes about once a minute.

/// Adds `by` to each key's value on `day` (the value is made when missing).
pub async fn add_counts(
    conn: &mut PgConnection,
    day: NaiveDate,
    counts: &[(String, i64)],
) -> DbResult<()> {
    if counts.is_empty() {
        return Ok(());
    }
    let days: Vec<NaiveDate> = counts.iter().map(|_| day).collect();
    let keys: Vec<&str> = counts.iter().map(|(k, _)| k.as_str()).collect();
    let ns: Vec<i64> = counts.iter().map(|(_, n)| *n).collect();
    sqlx::query(
        "INSERT INTO daily_stats (day, key, value)
         SELECT * FROM unnest($1::date[], $2::text[], $3::bigint[])
         ON CONFLICT (day, key) DO UPDATE
            SET value = daily_stats.value + EXCLUDED.value, updated_at = now()",
    )
    .bind(&days)
    .bind(&keys)
    .bind(&ns)
    .execute(conn)
    .await?;
    Ok(())
}

/// Raises `key` on `day` to `value` when that is more than it holds (a daily peak).
pub async fn raise_to(
    conn: &mut PgConnection,
    day: NaiveDate,
    key: &str,
    value: i64,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO daily_stats (day, key, value) VALUES ($1, $2, $3)
         ON CONFLICT (day, key) DO UPDATE
            SET value = greatest(daily_stats.value, EXCLUDED.value), updated_at = now()",
    )
    .bind(day)
    .bind(key)
    .bind(value)
    .execute(conn)
    .await?;
    Ok(())
}

/// Adds searches that found nothing to `day`. A day keeps at most [`MISSES_PER_DAY`] texts: past
/// that, only the texts already there are counted.
pub async fn add_misses(
    conn: &mut PgConnection,
    day: NaiveDate,
    misses: &[(String, i64)],
) -> DbResult<()> {
    if misses.is_empty() {
        return Ok(());
    }
    let have: i64 = sqlx::query_scalar("SELECT count(*) FROM search_misses WHERE day = $1")
        .bind(day)
        .fetch_one(&mut *conn)
        .await?;
    let room = (MISSES_PER_DAY - have).max(0);
    let texts: Vec<&str> = misses.iter().map(|(q, _)| q.as_str()).collect();
    let ns: Vec<i64> = misses.iter().map(|(_, n)| *n).collect();
    // The texts that fit are inserted or raised; the rest only raise a text already there.
    sqlx::query(
        "WITH incoming AS (
             SELECT q, n, row_number() OVER (ORDER BY n DESC, q) AS pos
               FROM unnest($2::text[], $3::bigint[]) AS t(q, n)
         )
         INSERT INTO search_misses (day, query, searches)
         SELECT $1, i.q, i.n FROM incoming i
          WHERE i.pos <= $4 OR EXISTS (SELECT 1 FROM search_misses m WHERE m.day = $1 AND m.query = i.q)
         ON CONFLICT (day, query) DO UPDATE SET searches = search_misses.searches + EXCLUDED.searches",
    )
    .bind(day)
    .bind(&texts)
    .bind(&ns)
    .bind(room)
    .execute(conn)
    .await?;
    Ok(())
}

/// Drops the zero-result searches of every day before `day`. Returns the rows dropped.
pub async fn forget_misses_before(conn: &mut PgConnection, day: NaiveDate) -> DbResult<u64> {
    Ok(sqlx::query("DELETE FROM search_misses WHERE day < $1")
        .bind(day)
        .execute(conn)
        .await?
        .rows_affected())
}

/// The texts searched most without finding an emote from `from` to `to`: text, searches.
pub async fn top_misses(
    conn: &mut PgConnection,
    from: NaiveDate,
    to: NaiveDate,
    limit: i64,
) -> DbResult<Vec<(String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT query, sum(searches)::bigint FROM search_misses
          WHERE day BETWEEN $1 AND $2
          GROUP BY query ORDER BY 2 DESC, query LIMIT $3",
    )
    .bind(from)
    .bind(to)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The first day the hourly stocks and the in-memory counters were kept, and the first day a
/// return of an account was noticed.
pub async fn insights_since(
    conn: &mut PgConnection,
) -> DbResult<(Option<NaiveDate>, Option<NaiveDate>)> {
    Ok(sqlx::query_as(
        "SELECT (SELECT min(day) FROM daily_stats WHERE key = 'stock_queue_pending'),
                (SELECT min(day) FROM daily_stats WHERE key = 'returns_since')",
    )
    .fetch_one(conn)
    .await?)
}

// Reads for the statistics page.

/// Every value from `from` to `to`, both included.
pub async fn values(
    conn: &mut PgConnection,
    from: NaiveDate,
    to: NaiveDate,
) -> DbResult<Vec<(NaiveDate, String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT day, key, value FROM daily_stats WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(from)
    .bind(to)
    .fetch_all(conn)
    .await?)
}

/// The first day with history (the backfill's first day); none before the worker's first run.
pub async fn history_start(conn: &mut PgConnection) -> DbResult<Option<NaiveDate>> {
    Ok(
        sqlx::query_scalar("SELECT min(day) FROM daily_stats WHERE key = $1")
            .bind(BACKFILL_MARK)
            .fetch_one(conn)
            .await?,
    )
}

/// The first day signed-in accounts and visitors were counted.
pub async fn counting_since(
    conn: &mut PgConnection,
) -> DbResult<(Option<NaiveDate>, Option<NaiveDate>)> {
    Ok(sqlx::query_as(
        "SELECT (SELECT min(day) FROM daily_stats WHERE key = $1),
                (SELECT min(day) FROM visitor_days)",
    )
    .bind(ACTIVE_ACCOUNTS)
    .fetch_one(conn)
    .await?)
}

/// When today's numbers were last written.
pub async fn updated_at(
    conn: &mut PgConnection,
    today: NaiveDate,
) -> DbResult<Option<DateTime<Utc>>> {
    Ok(
        sqlx::query_scalar("SELECT max(updated_at) FROM daily_stats WHERE day = $1")
            .bind(today)
            .fetch_one(conn)
            .await?,
    )
}

/// The ranked emotes: emote, channels showing it, sets holding it.
pub async fn ranks(conn: &mut PgConnection) -> DbResult<Vec<(Uuid, i32, i32)>> {
    Ok(
        sqlx::query_as("SELECT emote_id, channels, sets FROM emote_use_ranks ORDER BY rank")
            .fetch_all(conn)
            .await?,
    )
}

/// The emotes the most channels added since `since`: emote, adds, removes.
pub async fn most_added(
    conn: &mut PgConnection,
    since: DateTime<Utc>,
    limit: i64,
) -> DbResult<Vec<(Uuid, i64, i64)>> {
    Ok(sqlx::query_as(
        "SELECT emote_id, sum(adds)::bigint, sum(removes)::bigint FROM emote_channel_adds
          WHERE hour >= $1
          GROUP BY emote_id
         HAVING sum(adds) > 0
          ORDER BY 2 DESC, emote_id
          LIMIT $2",
    )
    .bind(since)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

// Visitors.

/// Unique visitors per day from `from` to `to`.
pub async fn visitors(
    conn: &mut PgConnection,
    from: NaiveDate,
    to: NaiveDate,
) -> DbResult<Vec<(NaiveDate, i64)>> {
    Ok(sqlx::query_as(
        "SELECT day, visitors FROM visitor_days WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(from)
    .bind(to)
    .fetch_all(conn)
    .await?)
}

/// The salt of `day`: `fresh` when this is the day's first, else the one already there.
pub async fn salt(conn: &mut PgConnection, day: NaiveDate, fresh: &[u8; 32]) -> DbResult<Vec<u8>> {
    sqlx::query(
        "INSERT INTO visitor_salts (day, salt) VALUES ($1, $2) ON CONFLICT (day) DO NOTHING",
    )
    .bind(day)
    .bind(&fresh[..])
    .execute(&mut *conn)
    .await?;
    Ok(
        sqlx::query_scalar("SELECT salt FROM visitor_salts WHERE day = $1")
            .bind(day)
            .fetch_one(conn)
            .await?,
    )
}

/// Counts a visit of `day` once per mark. True when it was the mark's first that day.
pub async fn count_visit(
    conn: &mut PgConnection,
    day: NaiveDate,
    mark: &[u8; 16],
) -> DbResult<bool> {
    let counted: Option<i64> = sqlx::query_scalar(
        "WITH new AS (
             INSERT INTO visitor_marks (day, mark) VALUES ($1, $2)
             ON CONFLICT DO NOTHING RETURNING 1
         )
         INSERT INTO visitor_days (day, visitors)
         SELECT $1, 1 FROM new
         ON CONFLICT (day) DO UPDATE SET visitors = visitor_days.visitors + 1
         RETURNING visitors",
    )
    .bind(day)
    .bind(&mark[..])
    .fetch_optional(conn)
    .await?;
    Ok(counted.is_some())
}

/// Drops the salts and marks of every day before `today`. Returns the salts dropped.
pub async fn forget_visitors_before(conn: &mut PgConnection, today: NaiveDate) -> DbResult<u64> {
    sqlx::query("DELETE FROM visitor_marks WHERE day < $1")
        .bind(today)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query("DELETE FROM visitor_salts WHERE day < $1")
        .bind(today)
        .execute(conn)
        .await?
        .rows_affected())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    #[test]
    fn berlin_days_turn_at_midnight_there() {
        // Winter: UTC+1.
        assert_eq!(berlin_day(at(2026, 12, 14, 22, 59)), day(2026, 12, 14));
        assert_eq!(berlin_day(at(2026, 12, 14, 23, 0)), day(2026, 12, 15));
        assert_eq!(berlin_day_start(day(2026, 12, 15)), at(2026, 12, 14, 23, 0));
        // Summer: UTC+2.
        assert_eq!(berlin_day(at(2027, 7, 1, 21, 59)), day(2027, 7, 1));
        assert_eq!(berlin_day(at(2027, 7, 1, 22, 0)), day(2027, 7, 2));
        assert_eq!(berlin_day_start(day(2027, 7, 2)), at(2027, 7, 1, 22, 0));
        // The switch days: 2027-03-28 starts in winter time, 2027-10-31 in summer time.
        assert_eq!(berlin_day_start(day(2027, 3, 28)), at(2027, 3, 27, 23, 0));
        assert_eq!(berlin_day_start(day(2027, 3, 29)), at(2027, 3, 28, 22, 0));
        assert_eq!(berlin_day_start(day(2027, 10, 31)), at(2027, 10, 30, 22, 0));
        assert_eq!(berlin_day_start(day(2027, 11, 1)), at(2027, 10, 31, 23, 0));
    }

    #[test]
    fn the_key_floor_orders_like_ulids_made_then() {
        let start = at(2026, 12, 14, 23, 0);
        let before: Uuid = Ulid::from_parts(
            u64::try_from((start - Duration::milliseconds(1)).timestamp_millis()).unwrap(),
            u128::MAX >> 48,
        )
        .into();
        let after: Uuid =
            Ulid::from_parts(u64::try_from(start.timestamp_millis()).unwrap(), 1).into();
        // Postgres compares uuids byte by byte, as `as_bytes` does.
        assert!(before.as_bytes() < key_floor(start).as_bytes());
        assert!(key_floor(start).as_bytes() < after.as_bytes());
    }

    #[test]
    fn running_totals_count_what_came_before_and_fill_quiet_days() {
        let by_day: BTreeMap<NaiveDate, i64> = [
            (day(2026, 12, 1), 3),
            (day(2026, 12, 3), 2),
            (day(2026, 12, 5), 1),
        ]
        .into();
        assert_eq!(
            running_totals(&by_day, day(2026, 12, 2), day(2026, 12, 5)),
            vec![
                (day(2026, 12, 2), 3),
                (day(2026, 12, 3), 5),
                (day(2026, 12, 4), 5),
                (day(2026, 12, 5), 6),
            ]
        );
        assert!(running_totals(&by_day, day(2026, 12, 6), day(2026, 12, 5)).is_empty());
    }

    #[test]
    fn every_flow_reads_from_its_day_on() {
        for flow in FLOWS {
            let sql = flow_sql(flow);
            assert!(sql.contains(&format!("WHERE {} >= $1", flow.at)), "{sql}");
            assert_eq!(sql.contains("$2"), flow.ulid_key, "{sql}");
        }
    }
}
