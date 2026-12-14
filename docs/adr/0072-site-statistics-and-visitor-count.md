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
