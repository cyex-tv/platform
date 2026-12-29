# 0047: Code generator, subscription grants, checkout-gated codes and subscriber-only cosmetics

> 2026/12/29: Paddle has been removed. What this says about it no longer applies; see [ADR 0108](0108-no-paddle.md).

- Status: accepted (owner decisions, 2026/12/01)
- Date: 2026/12/01
- Builds on: 0015 (chat cosmetics), 0016 (shop and redeem codes), 0038 (subscriber role), 0044 (event sets)

## Context
The owner asked for four things, pointing at the cyex deck's cosmetics admin (its Codes tab) as the model for a proper code generator. The deck was studied for behaviour only (AGENTS.md: nothing is copied from cyex-api or cyex.app):

1. A real generator: one custom code or a generated batch (count, prefix, length, a readable alphabet), uses per code and in total, a per-account limit, a validity window, a staff note, copy all / CSV, revoking, and a list of who redeemed.
2. A code that gives a subscription effect as well as cosmetics, and several cosmetics on one code.
3. A per-code flag that sends the person through the payment processor's onboarding before the code gives anything, "same as in the deck cosmetics codes".
4. A per-cosmetic flag: an active subscription is needed to *use* (show) it.

What cyex.tv had: batches of 1 to 1000 hashed codes (`PREFIX-` + 16 Crockford characters) with uses per code, an expiry, a shop item and any number of badges, paints and event sets, and Disable. Codes already gave several cosmetics. There was **no subscription model**: ADR 0038 made "subscriber" mean "holds a role whose `personal_set_slots` limit is set", and `accountSubscriptions` always answered an empty list.

What the deck does (reference notes, not committed): codes are 4 to 16 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789`, or a custom 4 to 32 character code; up to 12 rewards (Supporter+ days, badges); uses 1 to 1.000.000 or unlimited, one redeem per account; an optional start and expiry; a note. Codes with Supporter+ days carry `checkout: true`: redeeming one gives nothing and answers a Paddle checkout (a free trial of the plan for the code's days, card saved, auto-renewing after). The use is held for an hour, counted only when Paddle's webhook confirms, and the rewards arrive then.

## Decision

### Codes
- **One custom code or a generated batch.** `CodeBatchInput.code` makes one code staff typed: 4 to 32 letters, digits and dashes, upper-cased; `count` must be 1. Its text is kept on the code (`hint`) and shown to `codes.manage` (`CodeBatch.customCode`): staff chose it, it is usually said on stream. A code that already exists, once normalized, is `409 code_taken`.
- **Generated codes** are `length` (8 to 32, default 16, as before) random characters from the readable alphabet `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (31 characters, no 0, 1, I, L or O), drawn with rejection sampling from the OS random source, in groups of four after an optional prefix (0 to 12 letters or digits; empty is new). 8 characters are 39 bits, 16 are 79. They are still stored only as sha256 of the normalized text (upper case, no spaces or dashes, O read as 0, I and L as 1, so old Crockford codes keep working) and shown once, in `createCodeBatch`'s answer. Each code also keeps a **hint**, its last four characters, so staff can tell codes apart and revoke one without the code being shown again.
- **Limits:** `usesPerCode` 1 to 1.000.000 (was 10.000); `maxUses` over the whole batch (null: none); `perAccountLimit`, how many codes of the batch one account may redeem (null: any number, once each, as before; the form defaults to 1). Uses held by open checkouts count against all three. The batch row is locked while its limits are checked.
- **Window:** `startsAt` (null: now; more than a minute in the past is `bad_window`) and `expiresAt` (after the start). Redeeming before the start is `409 code_not_started`.
- **Note:** up to 500 characters, staff only.
- **Status** (`CodeBatch.status`): `SCHEDULED`, `ACTIVE`, `DISABLED`, `EXPIRED`, `USED_UP`.
- **Revoke:** `setRedeemCodeDisabled(id, disabled)` turns one code off or on; `enableCodeBatch` undoes `disableCodeBatch`. Nothing given is taken back (as the deck).
- **Lists:** `codeBatch(id)`, `redeemCodes(batchId)` (hint, uses, held uses, off) and `codeRedemptions(batchId)` (account, code hint, `DONE` or `PENDING`, times). Plain generated codes are never listed.
- **Export:** the website copies all, downloads `.txt` (as before) and `.csv` (code, batch, batch ID, what it gives, uses per code, start, expiry, checkout), made in the browser from the one answer that holds the codes. Cells that start with `=`, `+`, `-` or `@` are prefixed so a spreadsheet doesn't run them.

### What a code gives
Any mix of: a shop item's cosmetics, any number of badges and paints, event sets (unchanged), and **days of subscription** (`subscriptionDays`, 1 to 3650). A code with only days is valid. "Already owned" no longer applies when a code gives days.

### Subscriptions
- **The "subscription effect" is days of the subscriber plan**, added after any running period (so two 30-day codes give 60 days). There are no tiers in cyex.tv, so there is no tier field; `plan` is always `subscriber`.
- **Model:** a new table `account_subscriptions` (account, plan, source `code` | `staff` | `purchase`, the code and batch, `starts_at`, `ends_at`, `revoked_at`). Only codes write it for now. `accountSubscriptions` (staff) now lists these periods with `PAST` / `CURRENT` / `FUTURE`.
- **Who is a subscriber:** `account_is_subscriber(account)` is now *a running period* **or** a role with `personal_set_slots` (ADR 0038, unchanged). The review queue order (ADR 0042) follows. **While a period runs, the account counts as holding the role named "Subscriber" for every role limit** (owner decision 3): set capacity, personal-set slots, upload counts, media limits and the per-account rates. It is done where role limits are read for an account, `roles::limit_overrides_of`, which every effective-limit read goes through (`Limits::load`, so `limits.account`, uploads, sets and the rest), and in SQL in `personal_set_capacity`. Each role is listed once, so holding the role and a period gives its limits once. A grant forgets the account's cached limits; a lapse shows within the 30 s the cache keeps them. A role was considered instead of the table (assign the Subscriber role for N days): every role read would then need an expiry check, and the role path has no notion of time; a table of periods keeps "until when" exact and auditable, and leaves roles as they are.
- **Lapse** needs no job: everything that asks reads `ends_at > now()` at the time.

### Checkout-gated codes ("payment processor onboarding")
- **Meaning here:** as in the deck, the person goes through cyex.tv's Paddle checkout (cyex.tv's own Paddle account, ADR 0016; never cyex.app's) before the code gives anything. Typically the price is a subscription price with a free trial, so the person saves payment details and pays nothing today; the code's rewards are given when Paddle confirms the checkout.
- **Flag and price:** `requiresCheckout` with `checkoutPriceId` (`pri_…`, required with the flag, `bad_checkout` otherwise). Unlike the deck, staff set the flag per batch (the deck sets it automatically on every Supporter+ code); the form explains it.
- **Redeem:** after the usual checks the API holds one use for the account for an hour (`code_redemptions.status = 'pending'`), creates a Paddle transaction for one of the price (`custom_data.cyex_tv_code_redemption`), and answers `RedeemResult.checkout` (transaction, hosted link, client token, environment, `heldUntil`) with nothing given. Redeeming again while the hold lasts hands out the same transaction; after it, a new one (the old transaction is cancelled at Paddle, best effort). Without Paddle configured: `503 checkout_unavailable`. A Paddle failure ends the hold (`payment_provider_error`). A code giving days is refused with `409 already_subscribed` while the account has a running period, as the deck does.
- **Fulfilment only from the signed webhook:** `transaction.completed` is matched by the transaction ID stored on the hold (never by `custom_data`), and must be exactly one of the batch's price, quantity 1 (`code.checkout_mismatch` is audited otherwise and nothing is given). Then the code gives what it gives *at that time* and the use is counted (`code.redeemed` with `via: checkout`). A completion after the hour is still honoured. `transaction.canceled` ends the hold. Event IDs are recorded as before, so a replay does nothing.

### Subscriber-only cosmetics
- `badges.requires_subscription` and `paints.requires_subscription` (default false), on `Badge` and `Paint` (GraphQL and REST). Set with `createBadge` / `updateBadge` / `createPaint` / `updatePaint` (`requiresSubscription`, left out: unchanged) or `setCosmeticRequiresSubscription(kind, id, required)`, which the admin paint inspector uses because the paint studio's form is a separate piece of work. Needs `cosmetics.manage`; audited, publishes `cosmetic.updated`.
- **Ownership never changes.** Anyone can be granted, buy or redeem one.
- **Picking one** without being a subscriber is `403 subscription_required` (`selectCosmetics` with that badge or paint). A field left out keeps its pick and is never refused.
- **Showing:** every read of what an account shows (`userCosmetics`, `GET /v1/cosmetics/users`, `accountCosmetics`, `myCosmetics.badgeId/paintId`) replaces a subscriber-only pick by none when the account isn't a subscriber at that moment. The stored pick stays, so it shows again when they subscribe. `OwnedCosmetics` gains `subscribed` and `subscriptionEndsAt`; the picker shows such cosmetics locked with "Subscribers only".

### Permissions, errors, API
- No new permission: codes stay under `codes.manage`, the flag under `cosmetics.manage`, subscription periods are read with the existing `billing.view` / `subscriptions.manage` / `shop.orders`.
- New error codes: `code_not_started`, `code_limit_reached`, `already_subscribed`, `code_taken`, `bad_custom_code`, `bad_length`, `bad_max_uses`, `bad_account_limit`, `bad_days`, `bad_window`, `bad_checkout`, `subscription_required`.
- Additive only: new optional input fields, new fields with defaults, new types (`CodeBatchStatus`, `RedeemCodeEntry`, `RedeemCodeEntryPage`, `CodeRedemption`, `CodeRedemptionPage`, `CodeRedemptionStatus`, `CodeCheckout`), queries `codeBatch`, `redeemCodes`, `codeRedemptions`, mutations `enableCodeBatch`, `setRedeemCodeDisabled`, `setCosmeticRequiresSubscription`. Wider accepted ranges (`usesPerCode`, an empty prefix) accept more than before and refuse nothing that worked.
- Migration `20270106000101_code_generator.sql`.

## Owner decisions (2026/12/01)
1. The checkout flag is set per batch by staff (as built), not automatically on codes with days.
2. A subscriber is an account with a running period **or** one holding the Subscriber role (a role with `personal_set_slots`).
3. A running period acts like holding the role named "Subscriber" for every role limit while it lasts, not only personal-set slots (above).
4. Custom codes stay visible in full to `codes.manage`; generated codes are never shown again.

## Consequences
- **What is missing for a sold subscription:** cyex.tv does not sell a subscription plan yet. A checkout-gated code's Paddle price can be a recurring price with a trial, and Paddle will then bill after the trial, but cyex.tv does not yet handle `subscription.*` webhooks: renewals do not extend `account_subscriptions`, and a cancelled Paddle subscription does not end a period. Until that exists, use a one-off price (for example 0, to collect details) or accept that the code's days are what the person gets. The owner sets up the Paddle product and price and puts the price ID on the batch.
- A full refund or a chargeback of a checkout-gated code's payment (`adjustment.*`) ends the period the redeem gave and takes back its cosmetics and event sets, those nothing else gives (ADR 0016); `code_redemptions.refunded_at` marks it, the use stays counted, and the account can't redeem the code again. A partial or rejected one changes nothing. Each is audited as `code.checkout_refund`.
- Holds that expire without a checkout aren't swept; they stop counting at `held_until` and a later redeem replaces them. Their Paddle transactions stay open until Paddle expires them, unless the same account redeems again.
- A lapsed subscription sends no `user.cosmetics_updated` event: chat clients see the change on their next read of the account's cosmetics.
- `account_is_subscriber` runs for each selection that names a subscriber-only cosmetic on every public read; selections of ordinary cosmetics don't call it.
- Tests: `apps/api/tests/codes_flow.rs` (generation, custom codes, several cosmetics plus days, limits and windows, revoking, the redemption list, checkout-gated codes with a fake Paddle, subscriber-only selection and lapse) and unit tests in `apps/api/src/codes.rs`; web `lib/admin/shop-codes.test.ts`.

## Amendment 2026/12/04: gifted periods (ADR 0053)

- `account_subscriptions.source` also allows `gift`: a period a gifted subscription gave, tied to its gift by `gift_id` (unique, one period per gift). It stacks after the account's other time like any period. A refunded gift ends its period at once and moves the account's later periods up so no gap is left.

## Amendment 2026/12/26: a trial's hold lasts as long as its checkout

A code that starts a Polar trial holds its use until Polar's checkout runs out (at most a day), not for an hour: a trial started after the hour was one more use than the code had. A checkout that expires at Polar still frees the use at once. Paddle checkouts keep the hour.

## Amendment 2026/12/29: codes of your own batch

Whoever made a batch can't redeem its codes (`own_code`, 403), codes that start a trial included; the owner can. Nothing is held or counted.
