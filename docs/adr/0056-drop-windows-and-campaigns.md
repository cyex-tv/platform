# 0056: Time-limited subscriber drops, and campaigns

- Status: accepted (owner request, 2026/12/06; defaults below until the owner answers)
- Date: 2026/12/06
- Builds on: 0050 (subscriber cosmetics), 0043 (emote import), 0047 and 0055 (codes and code trials), 0049 (Polar), 0010 (permissions)

## Context
A subscriber step (0050) gives its cosmetics for as long as it exists. The owner wants monthly sets: a step's cosmetics can be earned only from its launch until an end, typically midnight at the end of the month, then the next set takes over or the drop stops. Earned cosmetics are kept forever, as now.

The owner also wants campaigns to bring people in: for a start, accounts that imported their emotes from another platform get a free 30-day subscription trial, through a real Polar checkout with a card on file, that does not renew unless the person turns renewal on. People who back out of Polar's checkout must be able to pick it up again, and a bold pop-up advertises the offer.

## Decision

### Drop windows
- **`subscriber_rewards.ends_at`** (nullable; null: no end). A step whose end has passed reads `ENDED` (a new `SubscriberRewardState` value), is listed apart from the running ones, and is never deleted by this. What it gave stays, and stays locked or unlocked by the 0050 rules (`requiresSubscription` and source `subscriber` are unchanged).
- **When a step gives:** launched, and its end not passed. A scheduled run (00:00 and 12:00 Europe/Berlin) checks the end against its slot, not the clock: the run of the midnight a window ends at still gives that window's step, so whoever qualified during the window gets it at "the next run". Every other run (Run now, Push now, a payment, a code) checks against now. "End now" sets the end to now; a run already going may still finish its page.
- **Presets in the dialog:** "End of this month" (the default for a new step): the first instant of the next month in Europe/Berlin, the scheduler's time zone, for the month the step starts in; "Custom date and time" (Berlin time); "No end". An end must be in the future and after the start (`bad_end_time`).
- **Editing:** the end of any step can be changed, including a running one (`SubscriberRewardInput.end`: `NONE`, `AT` with `endsAt`, `NOW`; left out on a change keeps it). `endSubscriberReward(id)` ends one now. Giving an ended step a new end in the future opens it again (an explicit, audited staff choice). Pushing an ended step is refused (`reward_ended`).
- **Replacing:** a new step can name `replacesId`, a step it replaces; in the same transaction the old one's end is set to the new one's start (launch now: now; scheduled: its launch time), unless it ends earlier already. A draft can't replace (`bad_replaces`). The website offers this when a new step starts while another of the same audience (same months) is still running.
- **One per month count, relaxed:** the unique index on `min_months` becomes unique among steps **with no end** (`subscriber_rewards_months_open`). Timed steps of one audience may follow each other and may overlap; `months_taken` now means "a step with no end exists for that many months".
- **Progress and "this month's cosmetics"** (`mySubscriberProgress`) count only steps that are still giving. Waiting counts on the board leave ended steps out.
- Audit: `subscriber_reward.ended` (end now, or replaced, with `replaced_by`); `created`/`updated` carry `ends_at`.

### Campaigns
- **`campaigns`**: name (staff), title and body (what people see), `trigger` (`emote_import`; a text column with a check so more can be added), `reward` (`subscription_trial`), `trial_days` (1 to 1000, Polar's longest), `auto_renew` (default **off**), `enabled` (default off), `starts_at`, `ends_at` (nullable), note. Active means enabled and inside the window.
- **Trigger `emote_import`:** the account has at least one emote that came in through an import of its own (`emote_import_items.outcome = 'imported'`), at any time. The import record stays when the emote is deleted later, so eligibility doesn't vanish. Worked out on every read; nothing is stored until the account acts.
- **`campaign_claims`** (campaign, account; one row each): `dismissed_at`, the latest `checkout_id`, `checkout_started_at` (first checkout), `claimed_at`, `claimed_via` (`trial` or `paid`), Polar's subscription ID.
- **`myCampaignOffers`** lists the active campaigns whose trigger the caller did, each with a state: `CLAIMED`; else `NOT_ELIGIBLE` with a reason (the anti-abuse rule); else `PENDING` (a checkout was started and not finished); else `ELIGIBLE`. `dismissed` says the pop-up was put away (`dismissCampaignOffer`); the offer stays on the subscription page.
- **Claiming** (`claimCampaignOffer(campaignId)`, the checkout rate limit): the campaign must be active (`campaign_ended`), not claimed (`campaign_claimed`), the trigger done and the account never subscribed (`campaign_not_eligible`), no live Polar subscription (`already_subscribed`), and no other payable subscription checkout (`checkout_open`). This claim's own checkout is handed out again while Polar can take it for 10 more minutes; otherwise a new Polar checkout of the monthly product with a free trial of `trial_days` is made (as 0055, tagged `cyex_tv_trial: campaign`) and stored as a pending `polar_subscriptions` row with `campaign_id`. A checkout Polar makes without a trial is never handed out (`trial_used`). Success URL `/me/subscription?campaign={CHECKOUT_ID}`. `startSubscriptionCheckout` and code trials treat a campaign's open checkout like any other (`checkout_open`).
- **Recovering an abandoned checkout:** the claim stays `PENDING` from the first checkout until it is claimed or the campaign ends; the pop-up and the subscription page say "Finish claiming your 30-day trial", and the same call resumes the open checkout or starts a new one. Polar's `checkout.expired` needs no handling.
- **The webhook decides** (never the return URL): the first `subscription.*` event of an unknown subscription whose checkout is a campaign's, while it is `trialing`, marks the claim claimed (once, under a row lock), gives a period of the trial's length as Polar set it (else `trial_days`), source **`campaign`** (`account_subscriptions.campaign_id`), gives the launched subscriber rewards the account now qualifies for (0050), and audits `campaign.claimed`. A finished checkout is therefore recognised even if the person never returns. A second live subscription of the account is handled as in 0055 (`duplicate`, revoked). A campaign that ended or was turned off meanwhile is still honoured: the person finished the checkout. If Polar gave no trial and the first month was paid, the claim is marked `paid` and nothing else changes.
- **Auto-renew off:** in the same transaction that marks the claim, the worker job `polar.subscription_revoke` is queued with `action: cancel` (reason `campaign_trial`): Polar's `PATCH /v1/subscriptions/{id}` with `cancel_at_period_end: true`, which ADR 0049 already uses and Polar documents. The trial runs to its end and the subscription then ends without a charge. The person can turn renewal on with `resumeSubscription` (the existing "Resume" on the subscription page). The job retries with backoff and audits every outcome. Doing it in the webhook was rejected: no Polar call is made while the webhook holds its transaction (0049).
- **Codes:** `CodeBatchInput.autoRenew` (default true, today's behaviour) and `CodeBatch.autoRenew`; `code_batches.auto_renew` (default true for every existing batch). False is only for trial codes (`bad_auto_renew` otherwise) and cancels renewal the same way when the code's trial starts (reason `trial_no_renew`).

### Anti-abuse
- One claim per account and campaign (primary key, row lock when marking it).
- **No trial for an account that has or had any subscription time or Polar subscription**: any period in `account_subscriptions` (paid, gifted, code, staff, refunded or not) or any `polar_subscriptions` row with a Polar subscription ID (a code trial included), other than this campaign's own. Message: "This offer is for accounts that haven't had a subscription yet." This also means one campaign trial per account in total: a trial from one campaign is subscription time for every other.
- The trigger itself needs emotes the account owns on 7TV, BTTV or FFZ, linked to a Twitch or Kick account it signed in with (0043), which is not free to repeat at scale. Polar's own "prevent trial abuse" setting (one trial per customer) stays the backstop: a checkout without a trial is never handed out.

### Permission
- `campaigns.manage`: see, create, change, switch and remove campaigns. Given by the migration to every role that allows `codes.manage` (a free trial behind a card is closest to making trial codes). A campaign nobody started claiming can be removed; one with started checkouts can only be turned off (`campaign_in_use`).

### API (additive)
- Types: `Campaign`, `CampaignInput`, `CampaignOffer`, `CampaignOfferState`, `CampaignTrigger`, `CampaignReward`, `SubscriberRewardEnd`; fields `SubscriberReward.endsAt`, `SubscriberRewardInput.end`, `.endsAt`, `.replacesId`, `CodeBatch.autoRenew`, `CodeBatchInput.autoRenew`; enum value `SubscriberRewardState.ENDED`.
- Queries `campaigns`, `myCampaignOffers`; mutations `createCampaign`, `updateCampaign`, `deleteCampaign`, `claimCampaignOffer`, `dismissCampaignOffer`, `endSubscriberReward`.
- Error codes `bad_end_time`, `reward_ended`, `bad_replaces`, `bad_auto_renew`, `campaign_in_use`, `campaign_ended`, `campaign_claimed`, `campaign_not_eligible`, `bad_title`, `bad_body`.
- Audit: `campaign.created`, `.updated`, `.deleted`, `.claim_started`, `.claimed`; `subscriber_reward.ended`.
- Migrations `20270120000101_drop_windows_and_campaigns.sql` (new checks on `account_subscriptions` `NOT VALID`) and `20270120000102_drop_windows_and_campaigns_validate.sql`.

### Website
- Admin, Subscribers: the step dialog's "Ends" block with the three presets (Berlin time named), the window on each step row ("Ends in 3 d", "Ended"), "End now", an "Ended" list apart from the running steps, and the replace question.
- Admin, Campaigns: list with counts, create and edit, on and off.
- Codes: an "Auto-renew after the trial" switch for trial codes.
- A campaign pop-up with its own 3D object (still under reduced motion), after a successful import and on later visits until claimed or dismissed; the offer and "Finish claiming your 30-day trial" on the subscription page.

## Defaults until the owner answers
Imports made before a campaign started count for it. Campaign trials don't stack with any earlier subscription, gift or code trial. No notification is sent when a campaign trial starts (the page polls, and Polar emails a receipt). A campaign that ends keeps claims already made; a checkout finished after the end is honoured.

## Consequences
- Monthly sets are a series of timed steps of one audience; ended steps pile up on the board and are folded away in the "Ended" list.
- **Not verified against real Polar** (no sandbox account; tested against a fake server, as 0055): that `cancel_at_period_end` on a `trialing` subscription ends it at the trial's end without a charge, and that the `subscription.updated` it causes leaves the trial's days alone (a cancel never shortens given time here either way). A real campaign trial should be walked through once before the campaign is switched on.
