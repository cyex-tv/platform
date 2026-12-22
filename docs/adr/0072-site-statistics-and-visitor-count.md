# 0072: Site statistics and the anonymous visitor count

- Status: accepted (owner decisions of 2026/12/14: a statistics page for staff with its own permission; daily signed-in accounts from session data and an anonymous daily visitor count, no cookies, website only)
- Date: 2026/12/14
- Builds on: 0004 (trending buckets), 0010 (roles and permissions), 0027 (ULID keys), 0035 (set change log), 0066 (yearly stats), 0071 (slots)

## Context
The owner wants to watch growth over time: users, visitors, emotes, sets, channels, reports and, for those who may see it, money. Most of it exists as timestamped rows, but counting big tables on every page view is not acceptable, and two numbers don't exist yet: how many people use the website each day, signed in or not. The browser extension's store listings promise "no tracking, no analytics", so nothing it does may be counted, and nothing may be stored per visitor.

## Decision

### Daily totals
- **Days are Berlin calendar days** (the owner's day; Postgres and `jiff` both know the zone, so daylight saving is handled). `cyex_tv_db::stats` has `berlin_day` and `berlin_day_start`.
- **Table `daily_stats`** (`day`, `key`, `value`): one number per day and key. The worker (`apps/worker/src/stats.rs`) runs every 10 minutes and at start:
  - **Flows** (what happened that day) are recounted for yesterday and today from their sources: accounts, connections linked per platform, emotes uploaded and imported, review decisions (`emote.approved` and `emote.rejected` in the audit log), set adds and removals (the set change log), channel adds and removals (the trending buckets), channels, sets and reports made, shop orders paid and subscription payments with their amounts per currency. Each source is read by its time index, or for tables with ULID keys by the key range of the day (a ULID starts with its time), so a run is cheap.
  - **Stocks** (how many there are) are read when today's are older than 55 minutes: accounts not deleted, live emotes (approved, not deleted or merged), channels, sets (not the global ones), slots in sets, and accounts per connection platform. The same run ranks the 20 emotes the most channels show into `emote_use_ranks`, with the sets each one is in.
  - **The first run backfills** every day since the first account or emote from the same tables. Stocks before that run count the rows that still exist by the day they were made (deleted rows are missing from history); set adds before the set change log's week come from the slots still in sets, and older removals are unknown. One transaction under an advisory lock, so two workers never do it twice.
- **Signed-in accounts per day** come from site sessions (`kind = 'site'`): accounts whose session was used since midnight, sampled every run and only ever raised within a day. A session's use is written at most hourly, so someone active only in the last hour of a day may count on the next. App and console sessions (cyex deck, scripts) are not counted. There is no history before the first run.

### Visitors
- **Where:** a beacon, `POST /v1/visit`, sent once per page load by the website's root layout. Counting in the API means the client address is read exactly as everywhere else (`limits::client_ip`: `CF-Connecting-IP` when `CYEX_TV_TRUST_CLOUDFLARE` is set); counting in the SvelteKit server hook would need a second trust rule for the web server's own proxy headers, and an internal endpoint with a shared secret.
- **What counts:** only requests whose `Origin` is the site's (`origin::is_allowed`), so the extension (another origin), other sites and scripts never count, and only browsers that run the page's script. User agents without `Mozilla/` or with a bot word (crawlers, link previews, monitors, headless browsers, HTTP libraries) are left out.
- **How:** the mark is the first 16 bytes of SHA-256 over the day's salt, the address and the user agent. The salt is 32 random bytes made by the day's first visit (`visitor_salts`, shared by all api instances); a mark is inserted into `visitor_marks` and, when it is new, `visitor_days.visitors` goes up by one. Once the day is over, its salt and marks are deleted (by the api on the next day's first visit and by the worker within 10 minutes), so the day's marks can't be tied to an address afterwards. Both tables are unlogged (never in the WAL; a crash empties them, which at worst counts a visitor twice that day). Only `visitor_days` is kept. No cookie is read or set.
- The marks are in the database rather than in each instance's memory so several api instances count a visitor once; they live only for their day.
- The privacy page says this in one line.

### Reading
- **GraphQL:** `siteStats(days)` needs `stats.view` (new, "See statistics"; the built-in Admin role gets it in the migration). It answers every day of the range (default 30, 0 for all) and as many days before (for the change against them), the ranked emotes and the emotes channels added most in the range. `siteMoneyStats(days)` needs `stats.view` **and** `shop.orders`, so the page alone never shows money.
- Emote numbers are about sets and channels (where an emote is), never chat usage, which cyex.tv does not count (ADR 0066). The page labels them that way.
- An api instance keeps each answer for a minute, after the caller's permissions are checked.

## Alternatives
- **Counting on every page view from `created_at`**: scans the biggest tables for each view.
- **Visitor marks in memory per instance**: double counts as soon as requests of one visitor reach two instances, and loses the day on a restart.
- **A cookie or a stored visitor ID**: needs consent and is exactly what the owner ruled out.
- **The SvelteKit hook on HTML requests**: counts without JavaScript, but needs the web server to trust proxy headers itself and to call the API with a secret; client-side navigations aren't HTML requests either, so it is no more complete.
- **A third-party analytics service**: sends visitors' addresses elsewhere.

## Consequences
- Statistics have history from the first account on, with the caveats above; signed-in accounts and visitors start on the day this ships.
- Visitors with JavaScript off or a blocker on `/v1/visit` are not counted.
- A new number is a new key in `daily_stats` (a flow or stock in `cyex_tv_db::stats`) and a field on `StatDay`; past days have it from the next backfill only if the table is emptied, otherwise from the day it ships.

## Amended 2026/12/22: more metrics, still almost no load

The owner wanted to see how the platform performs and what to build next, without the statistics
costing the server anything noticeable. Nothing below reads a big table per request or writes per
request. The page reads one extra query, `siteInsights(days)` (`stats.view`); the subscription numbers
ride on `siteMoneyStats` (`stats.view` and `shop.orders`), the same gate as money. Past days have a
number only from the day it first ran, except the funnel, which is backfilled once.

Rules: a **flow** is recounted for yesterday and today every 10 minutes from a time index or a ULID key
range; a **stock** is read about hourly (`NOW_STOCKS`), no history; a **counter** is an in-memory atomic
(or one bounded map) that `apps/api/src/telemetry.rs` writes about every minute with a handful of
statements (an add per key, so several API instances sum), once more at exit. A **monotone flow**
(`MONOTONE_FLOWS`) never lowers a stored value, for rows that are pruned soon after (webhook
deliveries keep 50 per webhook, sign-in codes expire).

| Metric (section) | Source | Kind | Cost |
|---|---|---|---|
| Accounts made, with a channel, with an emote in a set of their own, back in 7 / 30 days (Growth) | `accounts` by ULID range of the last 31 days, `channels_account`, `emote_sets_owner` and the set members' key; `accounts.first_return_at` | Recounted hourly for 31 days after the day, then final; the first run counts every day once | One grouped query hourly; the one-off pass reads accounts once |
| Return of an account | `accounts.first_return_at`, set by `sessions::mark_return` from the session touch (at most hourly per session) and a sign-in, only while null and only when the account is older than today | Written once per account | No write per request: one primary-key update inside a statement that already happens hourly |
| Searches, and the ones that found nothing (Search) | `search::search`: first page of a text-only emote search; counters `live_searches`, `live_searches_empty`; texts in `search_misses` (day, normalized text, count), no account or address | Counter | One atomic add; a miss takes a short lock on a map of at most 5.000 texts; the minute's top 500 are written; a day keeps at most 5.000 texts; rows are dropped after 90 days |
| Review queue size (Review) | `emotes` pending, `emotes_state` | Stock | One count hourly |
| Median and 90th percentile minutes from upload to a person's verdict | `emotes.reviewed_at - created_at` where `reviewed_by` is set, `emotes_reviewed`; a re-review replaces the verdict | Flow | Reads the day's reviews |
| Approval rate | the existing approved and rejected decisions | Page only | None |
| Failed uploads | failed `emote.transcode` jobs by `updated_at`, new partial index `jobs_failed_updated` | Flow | Tiny index on failed rows only |
| Subscribers now, new, renewals, ended, trials started and paid, gifts (Subscriptions, with money) | `account_subscriptions` (running periods; access that ran out with no later period, new index `account_subscriptions_ends`), `polar_subscription_payments` (`subscription_create` is new, later paid payments are renewals, the first paid payment of a trial's subscription is "trial paid"), `polar_subscriptions` (trial checkouts Polar has started), `subscription_gifts.paid_at`. Access is `ends_at`, which includes the 31-day month (ADR 0053); a period's billing end is only where the next stacks | Stock and flows | One count hourly; payments and periods are small tables |
| API keys made and used in 30 days (Developers) | `api_keys`, `last_used_at` | Stock | One count hourly |
| Desktop app sign-ins | `app_auth_codes.used_at` | Monotone flow | Reads the day's codes |
| Webhook deliveries and failures | `webhook_deliveries.created_at`, `state` | Monotone flow | Table is bounded to 50 per webhook |
| Rate-limit refusals | `ratelimit::Limiter::check_at`, one process-wide atomic | Counter | One atomic add on a refusal, nothing otherwise |
| Live connections: day's peak and average (Load) | `hub.stats()` sampled at each flush, per API instance | Counter | One lock-free read a minute |
| Requests, 5xx answers, 95th percentile answer time | `telemetry::track` middleware: three relaxed atomic adds per request into a histogram of fixed buckets (5, 10, 25, 50, 100, 250, 500, 1.000, 2.500, 5.000 ms and over); p95 is the upper bound of the bucket that holds it (`stats::percentile_ms`) | Counter | Negligible per request; 11 numbers a minute |
| Active channels per platform, channels per platform, channels made (Platforms) | `channels` and their active set's members (`emote_set_members_set_newest`): a channel is active when it changed its set or put an emote in the set it shows in the last 30 days | Stock and flow | One grouped query hourly |
| Badges and paints most accounts show, and how many own them (Cosmetics) | `cosmetic_selections` partial indexes and the entitlement tables' cosmetic indexes, into `cosmetic_use_ranks` | Stock (top 10 each) | Two small grouped queries hourly |

- **Not counted:** registered developer apps and active app sessions. `developer_apps` is not on the platform yet (ADR 0083); the two metrics are added when it is.
- **Privacy:** no new table holds an account ID; the funnel is counts per day, search texts are anonymous, `first_return_at` is a column on `accounts` and goes with the account. Erase needs no change.
- **Limits of the numbers:** live connections are per API instance (a second instance would need a sum); a search is counted only for the first page of a plain text search; the 7 and 30 day returns only count accounts made after returns were first noticed, and the page counts only the days whose window is over.
- **Page:** the new sections are titled Growth, Search, Review, Developers, Load, Platforms and Cosmetics under the existing ones, Subscriptions inside Money. Admin only, so no public changelog entry.
