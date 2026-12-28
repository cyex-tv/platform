# 0103: Emote slot settings

- Status: accepted (the owner's request, 2026/12/28)
- Date: 2026/12/28
- Amends: ADR 0057 (its numbers are now the defaults), ADR 0017 (what a channel set may hold)

## Context

Channel sets hold 1.000 emotes, and subscribed time unlocks 50 more a month up to 2.500 (ADR 0057). The three numbers were constants in Rust, in a SQL function, in a check on `accounts` and in the site's copy. The owner wants to change them without a release: raise what everyone starts with, the monthly step or the most, and have existing sets follow, except those given a number by hand.

## Decision

- `emote_slot_settings` is one row: `base`, `step`, `most`. `account_set_slots` (SQL) and `set_slots::Rules` (Rust) both read it. New accounts start at the base.
- Two permissions of their own: `slots.view` sees the page and the preview, `slots.manage` changes the numbers. The built-in Admin role has both.
- Saving writes the row and an audit entry (`emote_slots.settings_changed`), then raises everyone the new numbers give more, 500 accounts per statement. A channel set moves when its capacity is its account's old number: the same rule ADR 0057 uses each month. Any other number was set by hand and stays.
- Nobody loses slots. Lower numbers don't change what is stored; they only count for what is unlocked from then on. That keeps ADR 0057's promise that unlocked slots stay.
- A raise that is cut off is finished by the next subscriber run, which also catches up accounts under the base.
- The role limit `set_capacity_max` only counts above its built-in default of 1.000, so a base below or above it is what everyone gets. A role can still give more.
- Ranges: base 100 to 10.000, step 1 to 1.000, most from the base to 10.000. Larger sets make every chat client's download larger; staff can still give one set more by hand.
- The numbers are public (`emoteSlotSettings`). The site, the help articles and the subscription page read them, with the defaults until they load.

## Consequences

- Raising is one way in practice. The page says so and asks before saving.
- A set whose owner picked exactly the account's number by hand can't be told from one left alone, and moves with it.
- `limits.account` answers the live base as the default of `set_capacity_max`.
