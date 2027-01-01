# 0050: Subscriber cosmetics (rewards for subscribed months)

- Status: accepted (owner request and decisions, 2026/12/03)
- Date: 2026/12/03
- Builds on: 0015 (chat cosmetics), 0016 (shop and codes), 0047 (subscription periods, subscriber-only cosmetics), 0049 (Polar subscription)

## Context
A subscription gives the Subscriber role while a period runs (0047, 0049) and nothing else. The owner wants subscribers to get badges and paints: some for every subscriber, others from a number of subscribed months (month badges for 1, 3, 6, 12, 24 months), given out on a schedule, kept forever, and greyed out while the person isn't subscribed.

Owner decisions (2026/12/03):
1. Months are **total** subscribed time, not in a row: stopping and coming back continues the count.
2. Every day of a period counts, whether paid through Polar or from a code, gift or staff grant. The days of a refunded payment are taken off again.
3. A new subscriber gets what they qualify for at once, when their payment or code is handled; everything later (milestones, newly launched rewards) comes with the two daily runs or the staff button.
4. Given cosmetics are kept forever and always listed on the profile. Without a running subscription they are greyed out and can't be picked, and one being worn stops showing in chat until the person subscribes again.
5. Staff work in one place, **Admin, Cosmetics, Subscribers**: they pick existing badges and paints into bundles ("rewards", one per month step) and give them out. Badges and paints are still made with their own tools.

## Decision

### Model
- **`subscriber_rewards`**: `id`, `min_months` (0 = every subscriber, unique: one reward per month step, so the ladder has one card per step; two bundles at the same step add nothing a bigger bundle doesn't), `note` (internal, up to 200), `launch_at` (when it launches by itself; null: no time set), `launched_at` (null: not launched), `created_by`, `created_at`, `updated_at`.
- **`subscriber_reward_items`**: `reward_id`, and a `badge_id` or a `paint_id`, each **unique**: a cosmetic is in at most one reward (the picker shows it as "In the 6 months reward"). Deleting the cosmetic drops it from its reward (cascade). At most 20 per reward.
- **State** follows from the two times: `DRAFT` (not launched, no time), `SCHEDULED` (not launched, `launch_at` set; the next run after that time launches it), `LIVE` (launched). "Launch now" sets `launched_at`. A live reward isn't put back to draft (`reward_launched`): it has given things already. Only a launched reward gives anything.
- **Ownership stays in the entitlement graph.** A new entitlement source **`subscriber`** (additive, like `code` in 0016): the run inserts `badge_entitlements` / `paint_entitlements` rows with that source. A parallel ownership table was rejected: every ownership check (`owns`, selection, catalog release, export, erase) already reads the entitlement tables.
- **What a reward gave, kept: `subscriber_reward_grants`** (account, badge or paint, reward, the account's months then, when). It is the record a reward gave a cosmetic to an account, whatever else covers it, like `shop_order_entitlements` is for orders. It answers "1.234 have it", "57 waiting" (qualify now, no record yet), the entitlement page's "Given by the 6 months reward at 7 months", and keeps a given cosmetic when another source goes away (below). The run gives only where there is no record, so a staff revoke is never undone by the next run.
- **Other sources win.** One entitlement row exists per account and cosmetic. When staff, an order, a code or an event gives a cosmetic the account holds with source `subscriber`, the row takes the new source (it is never greyed out after that). When that source goes again (a refund, an event revoke, a staff revoke of the grant) and a reward record exists, the row goes back to source `subscriber` instead of being deleted: kept forever. This holds for every taker, including a purchase that races a run (its insert takes over a `subscriber` row on conflict). Revoking a row whose source is `subscriber` itself deletes it (an explicit, audited staff action), and the record keeps runs from giving it again.
- Editing `min_months` or the items of a live reward, or deleting it, never takes anything back. A cosmetic added to a live reward is given at the next run or push.

### Months
- **A month is 30 days of accumulated subscribed time** (stated in the admin dialog: "A month is 30 days of subscription in total. It doesn't need to be in a row.").
- Computed from `account_subscriptions`: the union of the periods (overlaps count once), each clipped to now, leaving out revoked periods (`revoked_at` is set by a full refund, 0049, so a refunded payment's days come off). `months = floor(seconds / 2.592.000)`. SQL function `account_subscribed_seconds(account, at)` (`range_agg` over `tstzrange`), and the same rule in Rust (`subscriber_rewards::subscribed_seconds`) for unit tests and the profile line.
- Periods are separate rows (a grant starts after the last one ends; nothing is extended in place), so no new storage is needed and past subscribers are counted from their existing rows: no backfill.
- **Who qualifies:** a live account (not deleted, not blocked) with a **running period** (`account_has_subscription`) and at least `min_months`. A subscriber role without a period (0047 decision 2) counts for subscriber-only cosmetics but not here: rewards are about subscribed time, and a role has none. Someone whose subscription ended gets newly launched rewards at once when they subscribe again.

### Locked ("greyed out")
- A cosmetic is **locked** for an account when its entitlement row's source is `subscriber`, the account has no running period, and "all cosmetics" is off. Derived on every read from the periods; stored and cached nowhere, so it changes exactly when a period starts or ends.
- The public reads (`/v1/cosmetics/users`, GraphQL `userCosmetics`, `accountCosmetics`) and `myCosmetics.badgeId/paintId` treat a locked pick like a subscriber-only one (0047): it shows as none, the stored pick stays and shows again on resubscribe. `selectCosmetics` refuses a locked one with `403 subscription_required`.
- `OwnedCosmetics` gains `lockedBadgeIds`, `lockedPaintIds` (subscriber-only ones without a subscription, and locked reward ones) and `rewardBadgeIds`, `rewardPaintIds` (held through a reward). The profile and the picker list them greyed out with "Needs a running subscription".
- **Staleness:** a period ending is time, not an event; nothing is purged. The selection reads check the period live in SQL, so a lapse shows on the next uncached read: `/v1/cosmetics/users` is `max-age=30, stale-while-revalidate=60` (at most 90 s at the CDN; up to 600 s only while the API is failing), the API's own read cache 5 s. No `user.cosmetics_updated` event is sent on a lapse (as in 0047). Every `user.cosmetics_updated` event and the public `cosmetics.selected` audit carry what shows, not the stored pick: a lapsed subscriber changing only their paint does not broadcast their locked reward badge.

### The run
- **One idempotent, set-based pass**: the run pages through the accounts with a running period by account ID (keyset, 1.000 per page), works out their months once, and in one short transaction per page gives every launched reward: `INSERT INTO subscriber_reward_grants ... SELECT` the page's accounts that reach the step and have no record, `ON CONFLICT DO NOTHING`, then the entitlement rows for those (`ON CONFLICT DO NOTHING`; an account owning it otherwise keeps its own source). Each entitlement actually created notifies the account once (`cosmetic.granted`, as a staff grant does, with `"via": "subscriber_reward"` and the months), and a cosmetic held for the first time is announced on the `cosmetics` topic.
- **When:** 01:00 and 13:00 Europe/Berlin (ADR 0102; 00:00 and 12:00 before), following daylight saving. No tz database is in the tree and adding one (`chrono-tz`) to `cargo deny` for two times a day isn't worth it: the EU rule (summer time from the last Sunday of March to the last Sunday of October, 01:00 UTC both) is a small tested function (`berlin_offset`, `due_slot`, `next_slot`). If the EU stops changing clocks, that function changes.
- **Worker:** a scheduler tick every minute records the latest due slot in `subscriber_reward_runs` (unique `slot`) and queues the job `subscriber_rewards.run`; a slot missed while the worker was down is the latest due slot at start, so it is caught up at once (one run covers everything pending). The job takes a session advisory lock (`pg_try_advisory_lock`), launches scheduled rewards whose time has passed, gives, and writes one audit entry per run with the counts (`subscriber_rewards.run`: launched, cosmetics given, accounts, trigger).
- **Staff:** "Run now" (all pending) and "Push now" (one reward; launches a draft or scheduled one first) queue the same job. A partial unique index allows one queued or running run at a time: a second request is `409 reward_run_busy` (the button shows "Running…"). Each page takes `FOR KEY SHARE` on the rewards it gives, so a reward deleted mid-run is skipped rather than breaking the batch; a push whose reward was deleted before it started fails (`the pushed reward was deleted`) instead of becoming a run of everything. A run records a heartbeat when it starts and after every page; one with no heartbeat for 2 hours (or queued and never started for 2 hours) is marked failed so the next can start, and a run failed that way never overwrites that state at its end. A job that finds the lock held waits without using up an attempt (`jobs::give_back_attempt`).
- **At once:** a Polar subscription payment (`grant_polar_order`) and a code with days give, in the same transaction as the period, through the same function the run uses, narrowed to the one account.

### Permissions (each its own, adjustable in the roles editor)
- `cosmetics.subscriber_rewards`: see the Subscribers page, create, edit, launch and remove rewards.
- `cosmetics.subscriber_run`: "Run now" and "Push now" (pushing a draft also needs `cosmetics.subscriber_rewards`, since it launches it).
- Split because giving out at once is the action with reach (notifications to every subscriber); defining a reward isn't. An additive migration gives both to every role that allows `cosmetics.grant` today.

### API (additive)
- Queries: `subscriberRewards` (the board: rewards with items, holders and waiting counts, running subscribers, the next run, the open run, the last 10 runs), `subscriberRewardPreview(minMonths, items, rewardId)` (how many accounts qualify now and how many cosmetics would be given), `mySubscriberProgress` (months so far and the next launched step; drafts and scheduled steps never show).
- Mutations: `createSubscriberReward`, `updateSubscriberReward`, `deleteSubscriberReward`, `pushSubscriberReward`, `runSubscriberRewards`.
- `EntitlementSource` and `GrantSource` gain `SUBSCRIBER`; `EntitlementGrant` gains `rewardId`, `rewardMonths`, `months`.
- Error codes: `bad_months`, `months_taken`, `cosmetic_in_reward`, `reward_launched`, `reward_run_busy`.
- Audit: `subscriber_reward.created` / `updated` / `deleted` / `pushed`, `subscriber_rewards.run_requested`, `subscriber_rewards.run`.
- Migration `20270113000101_subscriber_rewards.sql`.

### Privacy
`subscriber_reward_grants` rows of an erased account are deleted with its entitlements. `subscriber_rewards.created_by` and `subscriber_reward_runs.requested_by` are kept (who made a reward or started a run), like `badges.created_by`.

## Consequences
- Staff work on one page; the badge and paint editors show one read-only line with a link when a cosmetic is in a reward.
- A run touches every running subscriber once per reward item; at 1.000 per transaction this stays short for tens of thousands of subscribers.
- Tests: pure functions (months from periods with overlaps, refunds and gaps; the Berlin slots across both clock changes; who qualifies) in `crates/db/src/subscriber_rewards.rs`; Postgres tests in CI (`crates/db/tests/subscriber_rewards.rs`, `apps/api/tests/subscriber_rewards_flow.rs`): idempotent and concurrent runs, scheduled launch, the at-once path for Polar and codes, a refund not taking a given cosmetic away, locked on lapse and back on resubscribe, erase; permissions and the public reads hiding a locked pick; events and the audit carrying what shows; the revoke fallback; the heartbeat; a push of a deleted reward; waiting for the lock.
- The new source checks are added `NOT VALID` and validated by `20270113000102` in a transaction of their own, so the swap holds the table lock only briefly.

## Amendment 2026/12/04: gifted time and progress (ADR 0053)

- A paid gift gives the recipient the launched rewards they now qualify for at once, like a payment. A refunded gift's days come off (its period is revoked), as for a refunded payment; nothing given is taken back.
- `SubscriberProgress` gains `totalDays` (all subscribed days) and `currentCosmetics` (while subscribed: the every-subscriber reward and the highest launched step reached).

## Changed 2026/12/04: a refunded gift takes back what it earned (owner's decision)

Replaces "nothing given is taken back" above, for gifts only. A gift could be sent to an alt, the "every subscriber" reward collected, and the payment charged back.

- When a paid gift is refunded or charged back (Polar's `order.refunded` in full, which is also how a staff refund of a gift lands), in the same transaction that revokes its period: the recipient's months are counted again from the periods left (the same SQL as the runs), and every subscriber-reward record whose reward's current step needs more months than that is taken back. With no subscribed time left at all (none so far and no running period), the "every subscriber" step (0) goes too. A limited-time reward (`ends_at`, ADR 0056) goes when none of the periods left ran at the moment it was given. Records whose reward was deleted have no step and stay.
- Taking back deletes the record in `subscriber_reward_grants` and, only when the account's entitlement row is the reward's own (source `subscriber`), that row, clearing a pick of it. A row another source holds (staff grant, purchase, event, code, gift goal) stays; only the record under it goes. The account is told (`cosmetic.revoked` with a reason), and the gift's `shop.gift_refunded` audit lists what was taken (`subscriber_rewards_taken_back`).
- Because the record is deleted, the runs and the at-once path give the reward again once the account earns the months honestly. A staff revoke keeps the record and is never given again, as before; the two are told apart by the record being there or not.
- A lapse still takes nothing back (kept, locked). A refunded paid subscription payment takes nothing back either (unchanged; only its days come off).
- Code: `subscriber_rewards::take_back_unearned` (`crates/db`, rule in `still_earned`) and its API wrapper, called from `shop::polar_gift::order_refunded`. Tests: `crates/db/tests/subscriber_rewards.rs`, `apps/api/tests/subscription_gifts_flow.rs`.

## Amendment 2026/12/22: 30-day months of real subscribed time (owner)
- A paid or gifted month now keeps access 31 days (ADR 0053, "Changed 2026/12/22"). Reward months still count 30 days of subscribed time: the union of the account's live periods, clipped to now, refunded ones left out (`subscribed_seconds`, SQL `account_subscribed_seconds` with `range_agg`). A grace day the next period overlaps counts once; a grace day after which the account lapses counts, since it was subscribed then. Trials and gifts count their real days.
- So a paid month's 31 days count as 31; after several paid months the 30-day reward months tick slightly ahead of the purchases. That is accepted.

## Amendment 2027/01/01: one notification per reward (owner)
An account gets one `cosmetic.granted` notification for everything a reward newly gave it, not one per cosmetic. The kind and its fields stay (`kind`, `cosmetic_id` and `name` are those of the first cosmetic by name), so switches and other readers keep working; with more than one cosmetic the payload also has `items`, all of them. It leads to the monthly cosmetics on the subscription page. Notifications already sent are left as they are.
