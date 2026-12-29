# 0086. A campaign claimed once per platform linked

Builds on [0060](0060-campaign-trigger-rules.md) (trigger rules), [0081](0081-instant-campaign-gifts.md) (days given at once), [0082](0082-link-campaign-and-identity-ledger.md) (the link campaign) and [0085](0085-campaign-trial-after-current-time.md) (a trial after the running time). Until now every campaign was claimed once per account. The owner decided (2026/12/22) that a campaign can say whether the same person can claim it again: the link campaign once for each additional platform linked (Twitch, Kick, Discord), but only once per platform; the emote import campaign stays once, after the import.

## Decision

- **A setting per campaign.** `campaigns.repeat`: `once` (default, as before) or `per_trigger` (`CampaignRepeat` `ONCE` / `PER_TRIGGER` in GraphQL). `PER_TRIGGER` takes a `RULES` campaign only (`bad_repeat` otherwise): only rules fire with a key, and an import happens once. The admin editor shows "Can be claimed: Once / Once per platform linked", the second only for trigger rules.
- **Fires carry a key.** `account.linked` fires with the platform linked as its key. Each time a rule's conditions hold, the key is recorded once (`campaign_rule_fire_keys`, per rule, account and key), whether or not the rule fires once per account, so the rule's fire count reads as before. No other event has a key.
- **Claims carry the key.** `campaign_claims.claim_key` ('' for `once` and every claim made before) is part of the primary key. The key an account acts on (`campaigns::pick_key`) is the first fired key it hasn't claimed; when all are claimed, its newest claim (the offer reads `CLAIMED`, with that claim's `claimedAt`, so the thank-you of ADR 0082 shows for each platform). A `per_trigger` campaign no rule fired a key for behaves as `once`. Dismissing, a trial checkout, the webhook (by the checkout's claim) and the gift all act on that key's claim row.
- **The guards stay.** A login that was on another account that claimed the campaign keeps it closed for as long as the account has it (ADR 0082). The rule `platform-link` keeps `first_link = true` and `moved_identities = 0` (ADR 0082), so unlinking and linking again, a login moved from another account, or an account rebuilt from an old login gives nothing, and a second login of a platform already given finds that key claimed. The platform an account signed up with fires `account.created`, not `account.linked`, so it never counts.
- **Seed.** The migration sets the seeded "Link another platform" campaign to `per_trigger`; the import campaign stays `once`. An account given the link days before this has a claim with key ''; it can still be given them for a platform it links from now on.
- **Rewards.** Both kinds repeat. Days queue after the running time as every grant does; a trial is placed after the running time (ADR 0085).

## A repeated trial at Polar

Polar's "Prevent trial abuse" setting (Settings, Subscriptions; organisation-wide) gives each customer one trial across all products, matched by email, payment method or customer ID, and Polar records every trial even before it is switched on (https://polar.sh/docs/features/trials, read 2026/12/22). With it on, a second trial for the same person is not blocked: Polar's checkout says there is no free trial and offers the regular price. Here that is either refused before the checkout opens (`trial_used`, when Polar answers a checkout without a trial) or, when Polar only matches the person at checkout and they pay, the claim for that key is marked claimed by payment (`paid_instead`) and the paid month is added as any order is. So a trial campaign claimed per platform gives one trial per Polar customer while that setting is on; a link campaign is best given as days.

## Counts

The admin counts `started` and `claimed` count claims, so a person claiming for two platforms counts twice; `triggered` still counts accounts.
