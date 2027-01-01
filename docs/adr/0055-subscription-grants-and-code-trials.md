# 0055: Subscription time without a payment is a permission; code trials go through Polar

> 2026/12/29: Paddle has been removed. What this says about it no longer applies; see [ADR 0108](0108-no-paddle.md).

- Status: accepted (owner request and answers, 2026/12/04)
- Date: 2026/12/04
- Builds on: 0047 (codes and subscription periods), 0049 (Polar), 0053 (plans and gifts), 0010 (permissions)

## Context
A redeem code with subscription days gave the days at once (0047). The owner wants that to be something only chosen staff can do. Every other code that gives days has to take the person through Polar's payment onboarding for 0$, so a trial turns into a paid subscription unless it is cancelled.

## Decision

### Permission `subscriptions.grant`
- New, given to no role by a migration. It covers two things, both audited:
  - **`grantSubscription(accountId, days, reason)`**: 1 to 3650 days of the subscriber plan for a live account, with a reason (1 to 500 characters). A period with source `staff`, queued after any time the account has, like a code's or a gift's. The launched subscriber rewards the account then qualifies for are given at once (0050). More than ten years queued is refused (`subscription_limit_reached`), and so are days for oneself (`own_account`), unless it is the owner. Audit `subscription.granted` with the actor, days, reason and the period.
  - **Code batches with `skipCheckout`**: their codes give the days at once, as every code did before. Making one needs `codes.manage` and `subscriptions.grant`; it needs `subscriptionDays` and can't be combined with the Paddle checkout of 0047 (`bad_skip_checkout`).

### Every other code with days starts a free trial at Polar
- A code that gives subscription days, is not `skipCheckout` and has no Paddle checkout of its own (`requiresCheckout`, 0047, unchanged) is a **trial code**. This is decided when it is redeemed, so codes made before this ADR and not redeemed yet are trial codes too (owner's answer). Time already redeemed stays.
- **Redeem:** the use is held for an hour (as 0047's checkout codes), then `POST /v1/checkouts/` for the monthly product with `trial_interval: day`, `trial_interval_count` the code's days (at most 1000, Polar's longest; new trial batches are refused above that, `bad_days`), `allow_trial: true`, discounts off, `external_customer_id` the account. The checkout is stored like a subscription checkout (`polar_subscriptions`, `pending`) with `trial_code_id`, and its ID on the held use. `redeemCode` answers `checkout` with `provider: polar`; nothing is given yet. Redeeming again hands out the same checkout while it can be paid.
  - 2026/12/30: a use is now held for up to 2 hours; see [ADR 0110](0110-code-checkouts-held-two-hours.md).
- A checkout Polar answers **without a trial** (`trial_end`, `trial_interval_count` and `active_trial_interval_count` all missing) is never handed out: it would charge the full price at once. The hold is let go and the answer is `trial_used`.
- **Refused:** no Polar or no monthly product (`trial_unavailable`); a subscription that is live at Polar (`already_subscribed`: a trial can't be added to a renewing subscription); another subscription checkout that can still be paid (`checkout_open`). `startSubscriptionCheckout` in turn refuses while a trial checkout is open.
- **Trial started:** the first `subscription.created`, `.active` or `.updated` event whose subscription we don't know yet, whose `checkout_id` is a stored trial checkout, and whose `status` is `trialing`. The row takes Polar's subscription ID and state (`trialing` was already a live status), and the code gives everything it gives: cosmetics, event sets, and a period of the trial's length (source `code`; `trial_end - trial_start` in whole days, 1 to 1000, as Polar set it). The use is counted. Audited `code.redeemed` (`via: trial`) and `shop.subscription_trial_started`. Once per code and account: later events find the row by the subscription ID.
- **After the trial:** Polar charges the monthly price unless the subscription was cancelled (owner's answer). That order is an ordinary paid order of a known subscription (0049): one more period, queued after the trial's.
- **Cancelling** works as for any subscription (`cancelSubscription`, the portal). The trial's days stay; a cancel or revoke never shortens given time.
- **Polar gave no trial after all** (its "prevent trial abuse" setting gives one trial per customer and charges the regular price instead, telling the person so in the checkout): the first paid order of the trial checkout adds its paid period as usual, and the code gives the rest without its days (`via: trial_paid`).
- A 0-amount order of a trial's start, if Polar sends one, is ignored (not a `shop.subscription_mismatch`).
- A second subscription of one account (two checkouts completed) grants nothing, is marked `duplicate` and revoked at Polar, as in 0049.
- `checkout.expired` of a trial checkout lets go of the held use.
- `SubscriptionBilling.trial` says a trial runs; `renewsAt` is then the first payment.

### What stays
- Codes without subscription days are redeemed at once, as before (owner's answer).
- The Paddle checkout of 0047 (`requiresCheckout`) is unchanged.

## Consequences
- Additive API: permission `subscriptions.grant`; `grantSubscription`; `CodeBatchInput.skipCheckout`, `CodeBatch.skipCheckout`; `CodeCheckout.provider`; `SubscriptionBilling.trial`; error codes `bad_skip_checkout`, `trial_unavailable`, `trial_used`, `subscription_limit_reached`. Migration `20270117000101_subscription_grants.sql`: `code_batches.skip_checkout` (default false) and `polar_subscriptions.trial_code_id`.
- **Changed behaviour:** a code with days no longer works without Polar. Until the monthly product and the webhook are set up, such codes answer `trial_unavailable` unless their batch skips the checkout.
- **Owner steps:** the Polar webhook endpoint also needs `subscription.created` and `subscription.active` (docs/setup/owner-steps.md). Without them the trial's days are not given when it starts.
- An account that already renews can't use a trial code (changed by ADR 0112). Staff with `subscriptions.grant` can give it days instead.
- **Not verified against real Polar** (there is no sandbox account; tested against a fake server): that a per-checkout trial works on a product without a trial of its own; the trial fields of the checkout answer; which event carries `trialing` first and whether it has `checkout_id`, `trial_start` and `trial_end`; whether an order is made at the start of a trial; the `billing_reason` of the first payment after it; and how the trial-abuse setting shows in the API. A real trial should be walked through once before codes are handed out.
- Not built: taking back a staff grant from the site (the audit trail names each one), and telling the account by notification that staff gave it time.

## Amendment 2027/01/01: free days before the next charge (ADR 0117)

Days given by staff or by a code without a checkout put off the next charge of a renewing subscription. `subscriptions.grant` is also needed to set the days or the price of a shop item with days. See [ADR 0117](0117-subscription-days-in-shop-items.md).
