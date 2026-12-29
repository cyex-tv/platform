# 0085. A campaign trial starts after the time an account has

An account with subscription time running that isn't a live Polar subscription (gifted days, campaign or link-reward days, a gift subscription, time left on a cancelled one) could claim a campaign's Polar trial (ADR 0056, 0081). Polar's trial ran from the claim, so it was spent alongside the time the account already had, and the first charge came right after the trial. The owner decided (2026/12/22) that the trial goes in between: after the current time, before the first charge, so the renewal is pushed back.

## Decision

- **Polar's trial covers both.** `checkout_trial` reads where a new period would start (`subscriptions::next_start`, the billing end of the running time, ADR 0049's grace day left out) and asks Polar for `head + trial_days` days, `head` being the running time rounded up to whole days (`campaigns::head_days`). With nothing running `head` is 0 and the trial is the campaign's days, as before. `head` is stored on the checkout's row (`polar_subscriptions.trial_head_days`) and in the `campaign.claim_started` audit.
- **The webhook gives the campaign's days, not the head again.** When Polar says the trial started, the period given is Polar's length less the stored head (`campaigns::trial_days_given`), queued after the running time as every grant is. When a head was stored and that time still runs, it lasts at least until Polar's `trial_end` (`grant_campaign`'s `until`), so the rounding never leaves a gap before the first charge. When the running time went away between the checkout and the trial's start (a refunded gift or payment), only the campaign's days are given. Rows made before this have no head and are given Polar's length as before.
- **The offer says it.** `CampaignOffer.trialStartsAt` (additive, nullable) is where the trial would start when the account has time running and hasn't claimed it; the pop-up and the subscription page show "Starts after your current time ends on <date>".

## Polar's limit

Polar's checkout API takes `trial_interval` as `day`, `week`, `month` or `year` and `trial_interval_count` from 1 to 1000 (schema `minimum: 1`, `maximum: 1000`; https://polar.sh/docs/api-reference/checkouts/create-session, read 2026/12/22). A sum over 1000 days is asked for in whole weeks (up to 7000 days), past that in months of 28 days or more (at most 1000), always rounded up (`polar::trial_interval`): the first charge never comes before the time promised, and the period given runs to Polar's `trial_end`, so the extra days of rounding up (at most 6 in weeks) are the account's. Campaigns themselves stay at 1 to 1000 days.

## Cancelling

The time the account had before claiming is never changed by the trial: its periods keep their dates, and the trial's period only queues after them. Cancelling during the trial (or Polar ending the subscription) takes nothing away, so the account keeps at least its original end date, and the trial's days as given. A trial checkout started before time was given (`head` 0) keeps ADR 0081's rule: its days queue after whatever was given meanwhile.
