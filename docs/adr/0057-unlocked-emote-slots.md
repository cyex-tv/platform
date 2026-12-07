# 0057: Emote slots unlocked by subscribed time

- Status: accepted (owner request, 2026/12/07)
- Date: 2026/12/07
- Builds on: 0017 (sets, capacity), 0050 (subscriber cosmetics: subscribed months), 0055 (subscription grants and code trials), 0056 (campaign trials)

## Context
Every channel set holds up to 1.000 slots (the `set_capacity_max` role limit). The owner wants subscribing to unlock more: 1.050 the moment someone subscribes, 50 more for every month subscribed, up to 2.500. Unlocked slots are owned forever, subscribed or not. When slots unlock, every channel set of theirs that sat at the previous maximum moves up with them; a set the owner set lower keeps its number but can be raised up to what they unlocked.

## Decision

### The rule
- **Unlocked slots** = 1.000 when the account never had a subscription period start (a period not refunded, starting at or before now); otherwise `min(2500, 1000 + 50 * (whole subscribed months + 1))`. Just subscribed: 1.050; after 30 days of subscribed time: 1.100; the 30th month: 2.500.
- **Subscribed time** is the time subscriber rewards count (0050): the union of every period, paid, gifted, from a code, staff-granted or a campaign trial, each clipped to now, refunded (revoked) periods left out; a month is 30 days of it (`account_subscribed_months`).
- Rust: `set_slots::unlocked` (`SET_SLOTS_BASE` 1000, `SET_SLOTS_STEP` 50, `SET_SLOTS_MAX` 2500), unit-tested. SQL: `account_set_slots(account)`, the same rule, used by the migration and the run.

### Storage
- `accounts.set_slots_unlocked integer NOT NULL DEFAULT 1000`, checked 1.000 to 2.500 (added NOT VALID, validated in its own migration). It only ever goes up: a lapse or a refund never lowers it.
- The migration (`20270121000101_unlocked_emote_slots`) backfills accounts with subscribed time from the rule and moves their channel sets at exactly 1.000 (the old default) up to the backfilled number.

### When it is raised
- `set_slots::raise(account)` works out the rule; when it is more than stored it stores it and, in the same transaction, moves every channel set of that owner whose capacity equals the **old** stored number to the new one. A set its owner set lower stays; a set staff raised above stays. Audited once as `account.set_slots_unlocked` (old, new, the moved set IDs), with no actor. Not a `shop.`/`subscription.` action, so staff without billing access see it.
- Called wherever subscribed time is added, in that transaction: through `subscriber_rewards::give_now`, which every such path already calls (Polar subscription payments, paid gifts, redeemed codes with days, staff grants, campaign trial starts).
- And by every subscriber run but a push (the twice-daily schedule and Run now): `set_slots::raise_due` pages through accounts with a started period and room to grow, set-based, and raises those whose rule is above what is stored. This reaches accounts whose months grew before a lapse too. The run's audit entry counts them (`set_slots_raised`).

### Using it
- The most an owner (or their editors) may give a channel set without a staff permission is the highest of the `set_capacity_max` role limit, the owner's unlocked slots, and the set's capacity now. Staff rules are unchanged.
- A new channel set (sign-up's default set, `createSet`, imports) starts at the owner's unlocked slots. Personal, global and event sets are unchanged.

### API (additive)
- `Me.setSlots: SetSlots!`: `unlocked`, `max` (2.500), `step` (50), `next` (the number after the next step; null at the most) and `nextAt` (when the next step is reached while a subscription runs; else null).
- `SetCapacityRange.unlocked: Int`: the caller's own unlocked slots on their own channel set; null on anyone else's set (an editor doesn't learn about the owner's subscription) and on other kinds.

### Website
- The capacity field's hint on your own channel set says what you unlocked: "You've unlocked 1.100 slots. Each subscribed month adds 50, up to 2.500." (at the most: "You've unlocked 2.500 slots, the most."; before subscribing: "Subscribing adds 50 slots, and each subscribed month 50 more, up to 2.500.").
- The subscription page lists "Emote slots" with the plan's facts: "1.100 · 1.150 on 2027/01/12", or "2.500, the most".

## Consequences
- Raising happens at payments, codes, grants, gifts and trials at once, and otherwise at the next run (twice a day), so a month boundary can show a few hours late. `me.setSlots` and the capacity range already count the rule at read time, so the field takes the new number before the run stores it.
- A refund takes cosmetics back (0050) but never slots; sets keep what they hold either way.
