//! Site statistics (ADR 0072): the staff statistics page, read from the daily totals the worker
//! keeps (`cyex_tv_db::stats`), and the anonymous daily visitor count the website's beacon feeds.
//!
//! The page reads only small tables: the daily totals of the range, the day's visitors, the
//! ranked emotes and the channel adds of the range. An instance keeps an answer for [`TTL`] when
//! the binary turns the cache on, after the caller's permissions are checked.
//!
//! Visitors: a page of the website (its `Origin`) sends one beacon per load. The visit is counted
//! once a day per salted hash of the client address (as the limits read it) and user agent. The
//! salt is random, made for the day and dropped with the day's marks once it is over; only the
//! daily total is kept. No cookie is read or set, bots are left out by their user agent, and
//! nothing else (the extension, other sites, the API's own clients) is ever counted.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use axum::http::HeaderMap;
use axum::http::header::USER_AGENT;
use chrono::{DateTime, NaiveDate, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{reads, stats as db};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    MoneyAmount, MoneyDay, MoneyStats, SiteStats, StatDay, StatEmoteAdds, StatEmoteUse,
};
use cyex_tv_shared::permissions;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::catalog::require_any;
use crate::errors::{db_error, sqlx_error};
use crate::short_cache::ShortCache;
use crate::state::AppState;
use crate::views;

/// How long the api binary keeps a statistics answer.
pub const TTL: Duration = Duration::from_secs(60);
/// The range when none is asked for.
pub const DEFAULT_DAYS: u32 = 30;
/// The longest range; 0 asks for every day.
pub const MAX_DAYS: u32 = 3660;
/// Emotes in "most added".
const MOST_ADDED: i64 = 10;

/// The statistics caches and the day's visitor salt of one instance.
#[derive(Default)]
pub struct Stats {
    site: ShortCache<SiteStats>,
    money: ShortCache<MoneyStats>,
    salt: Mutex<Option<(NaiveDate, Vec<u8>)>>,
}

impl Stats {
    /// Keeps answers for `ttl` (zero: off).
    pub fn cached(ttl: Duration) -> Self {
        Self {
            site: ShortCache::new(ttl),
            money: ShortCache::new(ttl),
            salt: Mutex::default(),
        }
    }
}

/// The days of a range: (first, last) and the same number of days just before; `None` before
/// for every day.
fn range(
    days: u32,
    today: NaiveDate,
    history: Option<NaiveDate>,
) -> ((NaiveDate, NaiveDate), Option<(NaiveDate, NaiveDate)>) {
    if days == 0 {
        return ((history.unwrap_or(today).min(today), today), None);
    }
    let from = today - chrono::Days::new(u64::from(days - 1));
    let before_to = from.pred_opt().unwrap_or(from);
    let before_from = from - chrono::Days::new(u64::from(days));
    ((from, today), Some((before_from, before_to)))
}

fn asked_days(days: Option<u32>) -> u32 {
    days.unwrap_or(DEFAULT_DAYS).min(MAX_DAYS)
}

fn every_day(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    from.iter_days().take_while(|d| *d <= to).collect()
}

fn day_text(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

fn count(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// Sets `key` on `day`; false for a key that isn't a field (money, or a new key).
fn set_field(day: &mut StatDay, key: &str, n: i64) -> bool {
    let n = count(n);
    let field = match key {
        "accounts_new" => &mut day.accounts_new,
        "accounts_total" => &mut day.accounts_total,
        "links_twitch" => &mut day.links_twitch,
        "links_kick" => &mut day.links_kick,
        "links_discord" => &mut day.links_discord,
        "identities_twitch" => &mut day.identities_twitch,
        "identities_kick" => &mut day.identities_kick,
        "identities_discord" => &mut day.identities_discord,
        db::ACTIVE_ACCOUNTS => &mut day.active_accounts,
        "emotes_uploaded" => &mut day.emotes_uploaded,
        "emotes_imported" => &mut day.emotes_imported,
        "emotes_approved" => &mut day.emotes_approved,
        "emotes_rejected" => &mut day.emotes_rejected,
        "emotes_live" => &mut day.emotes_live,
        "set_adds" => &mut day.set_adds,
        "set_removes" => &mut day.set_removes,
        "slots_total" => &mut day.slots_total,
        "channel_adds" => &mut day.channel_adds,
        "channel_removes" => &mut day.channel_removes,
        "channels_new" => &mut day.channels_new,
        "channels_total" => &mut day.channels_total,
        "sets_new" => &mut day.sets_new,
        "sets_total" => &mut day.sets_total,
        "reports_new" => &mut day.reports_new,
        _ => return false,
    };
    *field = n;
    true
}

/// A day without its totals written (the worker was down) shows the day before's.
fn carry_totals(prev: &StatDay, day: &mut StatDay, written: &[&str]) {
    let carry = |key: &str| !written.contains(&key);
    if carry("accounts_total") {
        day.accounts_total = prev.accounts_total;
    }
    if carry("emotes_live") {
        day.emotes_live = prev.emotes_live;
    }
    if carry("channels_total") {
        day.channels_total = prev.channels_total;
    }
    if carry("sets_total") {
        day.sets_total = prev.sets_total;
    }
    if carry("slots_total") {
        day.slots_total = prev.slots_total;
    }
    if carry("identities_twitch") {
        day.identities_twitch = prev.identities_twitch;
    }
    if carry("identities_kick") {
        day.identities_kick = prev.identities_kick;
    }
    if carry("identities_discord") {
        day.identities_discord = prev.identities_discord;
    }
}

/// Builds the days from `from` to `to` out of the stored values and visitors.
pub fn build_days(
    from: NaiveDate,
    to: NaiveDate,
    values: &[(NaiveDate, String, i64)],
    visitors: &[(NaiveDate, i64)],
) -> Vec<StatDay> {
    let mut by_day: HashMap<NaiveDate, Vec<(&str, i64)>> = HashMap::new();
    for (day, key, n) in values {
        by_day.entry(*day).or_default().push((key.as_str(), *n));
    }
    let visitors: HashMap<NaiveDate, i64> = visitors.iter().copied().collect();
    let mut out: Vec<StatDay> = Vec::new();
    for date in every_day(from, to) {
        let mut day = StatDay {
            day: day_text(date),
            ..StatDay::default()
        };
        let mut written = Vec::new();
        for (key, n) in by_day.get(&date).map(Vec::as_slice).unwrap_or_default() {
            if set_field(&mut day, key, *n) {
                written.push(*key);
            }
        }
        if let Some(prev) = out.last() {
            carry_totals(prev, &mut day, &written);
        }
        day.visitors = count(visitors.get(&date).copied().unwrap_or(0));
        out.push(day);
    }
    out
}

/// The money of the days from `from` to `to`.
pub fn build_money(
    from: NaiveDate,
    to: NaiveDate,
    values: &[(NaiveDate, String, i64)],
) -> Vec<MoneyDay> {
    let mut by_day: HashMap<NaiveDate, MoneyDay> = HashMap::new();
    for (date, key, n) in values {
        let day = by_day.entry(*date).or_default();
        match key.as_str() {
            "orders_paid" => day.orders = count(*n),
            "subscription_payments" => day.subscription_payments = count(*n),
            other => {
                if let Some(currency) = other.strip_prefix("revenue_") {
                    day.revenue.push(MoneyAmount {
                        currency: currency.to_ascii_uppercase(),
                        cents: *n,
                    });
                }
            }
        }
    }
    every_day(from, to)
        .into_iter()
        .map(|date| {
            let mut day = by_day.remove(&date).unwrap_or_default();
            day.day = day_text(date);
            day.revenue
                .sort_by(|a, b| b.cents.cmp(&a.cents).then(a.currency.cmp(&b.currency)));
            day
        })
        .collect()
}

async fn emotes_by_id(
    conn: &mut PgConnection,
    ids: &[Uuid],
    cdn_url: &str,
) -> ApiResult<HashMap<Uuid, cyex_tv_shared::model::Emote>> {
    let rows = reads::emotes(conn, ids).await.map_err(db_error)?;
    let built = views::emotes(conn, &rows, cdn_url)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(|r| r.id).zip(built).collect())
}

/// The statistics page: every day of the last `days` (default 30, 0 for all) and as many before,
/// the emotes the most channels show and the ones they added most in the range. Needs
/// `stats.view`.
pub async fn site_stats(
    state: &AppState,
    caller: &Caller,
    days: Option<u32>,
) -> ApiResult<SiteStats> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::STATS_VIEW]).await?;
    let days = asked_days(days);
    let cache_key = days.to_string();
    if let Some(hit) = state.stats.site.get(&cache_key) {
        return Ok(hit);
    }
    let now = Utc::now();
    let today = db::berlin_day(now);
    let history = db::history_start(&mut conn).await.map_err(db_error)?;
    let ((from, to), before) = range(days, today, history);
    let read_from = before.map_or(from, |(f, _)| f);
    let values = db::values(&mut conn, read_from, to)
        .await
        .map_err(db_error)?;
    let visitors = db::visitors(&mut conn, read_from, to)
        .await
        .map_err(db_error)?;
    let mut all = build_days(read_from, to, &values, &visitors);
    let previous_days = match before {
        Some((f, t)) => {
            let n = every_day(f, t).len().min(all.len());
            all.drain(..n).collect()
        }
        None => Vec::new(),
    };
    let updated_at = db::updated_at(&mut conn, today).await.map_err(db_error)?;
    let (active_since, visitors_since) = db::counting_since(&mut conn).await.map_err(db_error)?;

    let ranks = db::ranks(&mut conn).await.map_err(db_error)?;
    let added = db::most_added(&mut conn, db::berlin_day_start(from), MOST_ADDED)
        .await
        .map_err(db_error)?;
    let ids: Vec<Uuid> = ranks
        .iter()
        .map(|r| r.0)
        .chain(added.iter().map(|a| a.0))
        .collect();
    let mut emotes = emotes_by_id(&mut conn, &ids, &state.cdn_url).await?;
    let top_emotes = ranks
        .iter()
        .filter_map(|(id, channels, sets)| {
            Some(StatEmoteUse {
                emote: emotes.get(id)?.clone(),
                channels: u32::try_from(*channels).unwrap_or(0),
                sets: u32::try_from(*sets).unwrap_or(0),
            })
        })
        .collect();
    let most_added = added
        .iter()
        .filter_map(|(id, adds, removes)| {
            Some(StatEmoteAdds {
                emote: emotes.remove(id)?,
                channels_added: u32::try_from(*adds).unwrap_or(u32::MAX),
                channels_removed: u32::try_from(*removes).unwrap_or(u32::MAX),
            })
        })
        .collect();
    let answer = SiteStats {
        range_days: days,
        from: day_text(from),
        to: day_text(to),
        updated_at: updated_at.map(views::time),
        active_since: active_since.map(day_text),
        visitors_since: visitors_since.map(day_text),
        days: all,
        previous_days,
        top_emotes,
        most_added,
    };
    state.stats.site.put(cache_key, answer.clone());
    Ok(answer)
}

/// Money per day: shop orders paid and subscription payments, as taken per currency. Needs
/// `stats.view` and `shop.orders`.
pub async fn money_stats(
    state: &AppState,
    caller: &Caller,
    days: Option<u32>,
) -> ApiResult<MoneyStats> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::STATS_VIEW]).await?;
    require_any(&mut conn, caller, &[permissions::SHOP_ORDERS]).await?;
    let days = asked_days(days);
    let cache_key = days.to_string();
    if let Some(hit) = state.stats.money.get(&cache_key) {
        return Ok(hit);
    }
    let today = db::berlin_day(Utc::now());
    let history = db::history_start(&mut conn).await.map_err(db_error)?;
    let ((from, to), before) = range(days, today, history);
    let values = db::values(&mut conn, before.map_or(from, |(f, _)| f), to)
        .await
        .map_err(db_error)?;
    let answer = MoneyStats {
        range_days: days,
        from: day_text(from),
        to: day_text(to),
        days: build_money(from, to, &values),
        previous_days: before.map_or_else(Vec::new, |(f, t)| build_money(f, t, &values)),
    };
    state.stats.money.put(cache_key, answer.clone());
    Ok(answer)
}

// Visitors.

/// User agents of crawlers, link previews, monitors and scripts: never counted.
const BOT_WORDS: &[&str] = &[
    "bot",
    "crawl",
    "spider",
    "slurp",
    "headless",
    "lighthouse",
    "pagespeed",
    "preview",
    "facebookexternalhit",
    "embedly",
    "monitor",
    "uptime",
    "pingdom",
    "curl",
    "wget",
    "python",
    "httpclient",
    "okhttp",
    "go-http",
    "java/",
    "node-fetch",
    "axios",
    "postman",
    "insomnia",
    "phantomjs",
    "puppeteer",
    "playwright",
    "selenium",
    "scrapy",
    "feedfetcher",
    "validator",
];

/// Whether a user agent is a bot or no browser at all (empty, or without `Mozilla/`, as every
/// browser sends).
pub fn is_bot(user_agent: &str) -> bool {
    let ua = user_agent.to_ascii_lowercase();
    ua.trim().is_empty() || !ua.contains("mozilla/") || BOT_WORDS.iter().any(|w| ua.contains(w))
}

/// The day's mark of a visitor: the first 16 bytes of SHA-256 over the salt, the address and
/// the user agent.
pub fn mark(salt: &[u8], ip: &str, user_agent: &str) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update([0]);
    hash.update(ip.as_bytes());
    hash.update([0]);
    hash.update(user_agent.as_bytes());
    let digest = hash.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

/// The salt of `today`, from this instance's memory or the database (which makes it when it is
/// the day's first). Taking a new day's salt drops the past days' salts and marks.
async fn salt(state: &AppState, conn: &mut PgConnection, today: NaiveDate) -> ApiResult<Vec<u8>> {
    {
        let held = state
            .stats
            .salt
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((day, salt)) = held.as_ref()
            && *day == today
        {
            return Ok(salt.clone());
        }
    }
    let mut fresh = [0u8; 32];
    getrandom::fill(&mut fresh).map_err(|err| {
        tracing::error!(error = %err, "no random salt");
        cyex_tv_shared::error::ApiError::unavailable("No random source.")
    })?;
    db::forget_visitors_before(conn, today)
        .await
        .map_err(db_error)?;
    let salt = db::salt(conn, today, &fresh).await.map_err(db_error)?;
    *state
        .stats
        .salt
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some((today, salt.clone()));
    Ok(salt)
}

/// Counts a page visit of the website at `now`, once a day per visitor. Only a request from a
/// page of the site counts, and no bot. Returns whether this was the visitor's first today.
pub async fn record_visit(
    state: &AppState,
    headers: &HeaderMap,
    ip: &str,
    now: DateTime<Utc>,
) -> ApiResult<bool> {
    if !cyex_tv_auth::origin::is_allowed(state.auth.config(), headers) {
        return Ok(false);
    }
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if is_bot(user_agent) || ip.is_empty() {
        return Ok(false);
    }
    let today = db::berlin_day(now);
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let salt = salt(state, &mut conn, today).await?;
    db::count_visit(&mut conn, today, &mark(&salt, ip, user_agent))
        .await
        .map_err(db_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn a_range_ends_today_and_compares_with_as_many_days_before() {
        let today = d(2026, 12, 14);
        let ((from, to), before) = range(7, today, Some(d(2026, 1, 1)));
        assert_eq!((from, to), (d(2026, 12, 8), today));
        assert_eq!(before, Some((d(2026, 12, 1), d(2026, 12, 7))));
        // All days: from the first day with history, nothing before.
        assert_eq!(
            range(0, today, Some(d(2026, 11, 17))),
            ((d(2026, 11, 17), today), None)
        );
        assert_eq!(range(0, today, None), ((today, today), None));
        assert_eq!(asked_days(None), 30);
        assert_eq!(asked_days(Some(100_000)), MAX_DAYS);
    }

    #[test]
    fn days_fill_gaps_and_carry_totals_but_not_flows() {
        let values = vec![
            (d(2026, 12, 1), "accounts_new".to_owned(), 4),
            (d(2026, 12, 1), "accounts_total".to_owned(), 100),
            (d(2026, 12, 1), "revenue_eur".to_owned(), 999),
            (d(2026, 12, 3), "accounts_total".to_owned(), 103),
        ];
        let visitors = vec![(d(2026, 12, 2), 17)];
        let days = build_days(d(2026, 12, 1), d(2026, 12, 3), &values, &visitors);
        assert_eq!(days.len(), 3);
        assert_eq!(days[0].day, "2026-12-01");
        assert_eq!((days[0].accounts_new, days[0].accounts_total), (4, 100));
        // The 2nd has no row: the total carries, new accounts don't.
        assert_eq!((days[1].accounts_new, days[1].accounts_total), (0, 100));
        assert_eq!(days[1].visitors, 17);
        assert_eq!(days[2].accounts_total, 103);
    }

    #[test]
    fn money_is_per_currency_largest_first() {
        let values = vec![
            (d(2026, 12, 1), "orders_paid".to_owned(), 2),
            (d(2026, 12, 1), "revenue_usd".to_owned(), 500),
            (d(2026, 12, 1), "revenue_eur".to_owned(), 1_200),
            (d(2026, 12, 1), "accounts_new".to_owned(), 9),
        ];
        let days = build_money(d(2026, 12, 1), d(2026, 12, 2), &values);
        assert_eq!(days[0].orders, 2);
        assert_eq!(days[0].revenue[0].currency, "EUR");
        assert_eq!(days[0].revenue[1].cents, 500);
        assert_eq!(
            days[1],
            MoneyDay {
                day: "2026-12-02".to_owned(),
                ..MoneyDay::default()
            }
        );
    }

    #[test]
    fn bots_and_scripts_are_not_visitors() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        assert!(!is_bot(chrome));
        assert!(!is_bot(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1"
        ));
        for bot in [
            "",
            "curl/8.5.0",
            "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/120.0 Safari/537.36",
            "Mozilla/5.0 (Windows NT 10.0) Chrome-Lighthouse",
            "python-requests/2.31",
            "Discordbot/2.0",
        ] {
            assert!(is_bot(bot), "{bot}");
        }
    }

    #[test]
    fn a_mark_changes_with_the_salt() {
        let a = mark(&[1; 32], "203.0.113.7", "Mozilla/5.0");
        assert_eq!(a, mark(&[1; 32], "203.0.113.7", "Mozilla/5.0"));
        assert_ne!(a, mark(&[2; 32], "203.0.113.7", "Mozilla/5.0"));
        assert_ne!(a, mark(&[1; 32], "203.0.113.8", "Mozilla/5.0"));
        // The separator keeps "ab" + "c" apart from "a" + "bc".
        assert_ne!(mark(&[1; 32], "ab", "c"), mark(&[1; 32], "a", "bc"));
    }
}
