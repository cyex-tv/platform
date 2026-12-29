# 0066: Yearly stats

- Status: proposed (owner decision of 2026/12/11: light tracking from 2027, no Wrapped page yet)
- Date: 2026/12/11
- Builds on: 0004 (search ranking), 0035 (caching); uses the stored channel counts (`emotes.channel_count`)

## Context
The owner wants a "Wrapped" for 2027 later. Nothing is built for 2026. Tracking starts on 2027-01-01 00:00 Europe/Berlin and is split by year automatically. Most Wrapped numbers already exist as timestamped rows, so nothing needs counting while the year runs; only numbers that are a current state (and so can't be rebuilt after the year) need a snapshot.

## Decision
- **Year boundaries:** Berlin calendar years. New Year is always in winter time (CET, UTC+1), so year Y starts at 23:00 UTC on 31 December of Y-1, whatever the daylight-saving dates are. `cyex_tv_db::yearly_stats` has `berlin_year_start(year)`, `berlin_year(instant)` and `year_to_snapshot(now)`. Reads of timestamped tables use `[berlin_year_start(Y), berlin_year_start(Y+1))`.
- **Table `yearly_stats`** (`year`, `scope` account | emote | meta, `subject_id`, `key`, `value`): one row per value. `year` has a CHECK of 2027 or later, so earlier years can't be written. A `meta` row `snapshot_done` marks a year as done. Erasing an account deletes its rows.
- **Worker:** with the periodic clean-up (which also runs at start) the worker asks for `year_to_snapshot(now)`: the year that just ended, none before 2027 is over. The snapshot is one transaction that claims the `meta` row (`ON CONFLICT DO NOTHING`) and writes the values, so it runs once per year however many workers or restarts there are. A worker that was down over New Year catches up when it starts; the values then read that moment's state, which is the best that exists.
- **Snapshot values (all of them, small):** `emote / channels_using` (the stored channel count of each emote shown in at least one channel) and `account / live_set_size` (the emotes in the biggest active set among the account's channels).
- No per-event counters, no new indexes on hot tables, no job per account.

## Where each future Wrapped number comes from
| Wrapped number | Source | Kind |
|---|---|---|
| Emotes the account uploaded this year | `emotes.created_at` with `owner_account_id` (and `uploaded_by` when an editor uploaded) | existing table |
| Emotes imported this year | `emote_imports.finished_at` per `account_id`, and `emote_import_items.done_at` where `outcome` is `imported`; `imported_emotes.imported_at` has one row per emote brought in | existing table |
| Emotes added to sets this year | `emote_set_members.added_at`, `added_by` | existing table |
| Edits, renames, removals, moderation actions | `audit_log.created_at`, `actor_account_id` and target. Ordinary set edits stay for 400 days (ADR 0016, account activity), so a year is complete until the end of the next January | existing table |
| Cosmetics earned and grants (subscriber rewards, gift goals, codes) | `subscriber_reward_grants.given_at`, `event_gift_goal_grants.given_at`, `code_redemptions.redeemed_at`, `badge_entitlements.granted_at`, `paint_entitlements.granted_at` | existing table |
| Subscription months and gifts | `account_subscriptions` (`starts_at`, `ends_at`), `subscription_gifts` (`paid_at`, `buyer_id`, `recipient_id`, `months`), `polar_subscriptions` | existing table |
| Account's first sign-in year, deck first sign-in | `accounts.created_at`, `deck_first_sign_in_at` | existing table |
| How many channels showed the account's emotes at year end | `yearly_stats` `emote / channels_using` summed over the account's emotes | snapshot |
| Most-used emote of the year (by channels) | `yearly_stats` `emote / channels_using`, ranked | snapshot |
| Size of the account's live set at year end | `yearly_stats` `account / live_set_size` | snapshot |

Numbers about emote use in chat are not tracked by cyex.tv and are not part of this.

## Alternatives
- **Count events as they happen** (a counter row per account and year): more writes on every upload and edit for numbers the timestamps already give.
- **Snapshot every account's whole profile:** large and mostly redundant with the tables above.
- **A time-zone crate** for Berlin: not needed, as New Year never falls in summer time.

## Consequences
- Wrapped can be built later from existing tables plus two snapshot keys; adding a key needs only a line in `snapshot_year` before the first year end it should cover.
- 2026 has no snapshot and no Wrapped.
