# 0061: Reward steps count the month you are in

- Status: accepted (owner request, 2026/12/08)
- Date: 2026/12/08
- Changes: 0050 (subscriber rewards), "Months"

## Context
0050 counts finished months: `months = floor(subscribed seconds / 30 days)`, so the "1 month" step needed 30 days of subscription, and a new subscriber got only the every-subscriber step. The owner sets the steps up as a ladder of month badges (1, 2, 3, 6, 9, 12, 15 months …) and wants them to follow the subscription: the 1 month badge the moment someone first subscribes, the 2 months badge at the next run after their first renewal, the 3 months badge after the second, and so on.

## Decision
- A reward step counts **the month the account is in**, not the months it finished. A month is still 30 days of subscribed time in total, not in a row, refunded periods left out (0050).
- With a running period: finished months + 1. Subscribing starts month 1, so the 1 month step is given at once by the at-once path (payment, code, staff gift); 30 days in (the first renewal of a monthly plan), month 2 starts and the next run gives the 2 months step.
- Without a running period (lapsed, or after a refunded gift): the months the remaining time reached, a started one counted (rounded up). Ten honest days still earn month 1; a lapse right at the end of month 1 doesn't count month 2. No time and no period: 0, so a refund that leaves nothing takes even the every-subscriber step back (as in 0050).
- SQL `account_reward_months(account)` (migration `20270125000101_reward_months.sql`), the same rule in Rust `subscriber_rewards::reward_months`. The runs, the at-once path, the board's waiting counts, the preview, the take-back after a refund and `mySubscriberProgress.months` use it.
- `account_subscribed_months` (finished months) stays as it was: the emote slots count from it (they already add 1).
- The every-subscriber step (0) and the 1 month step now go to the same people at the same time; both stay, since staff may use either.

## Consequences
- Everyone who is subscribed now moves up one step at the next run (and gets that step's cosmetics then); nothing is taken away.
- The hub's ladder reads "1 of 2" for a new subscriber and fills towards month 2 with the days.
- A 30 day month runs a little ahead of calendar months (about 5 days a year), as before.
