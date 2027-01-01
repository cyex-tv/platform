//! GraphQL: shop.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    CartGiftCheck, CartLine, Checkout, CodeBatch, CodeBatchInput, CodeBatchPage,
    CodeRedemptionPage, CreatedCodeBatch, Order, OrderPage, OrderStatus, Recipient,
    RedeemCodeEntry, RedeemCodeEntryPage, RedeemResult, RevealedCodePage, ShopBannerInput,
    ShopItem, ShopItemInput, ShopLayout, ShopLayoutInput, ShopSettings, ShopStatus,
    SubscriptionBilling, SubscriptionCheckout,
};
use cyex_tv_shared::model::{GiftKind, Platform, ReceivedGift, SentGift, SubscriptionPlan};

use super::{api_error, caller, caller_opt, state};
use crate::account::shown_login;
use crate::{codes, idempotency, shop, subscription, subscription_gifts};

#[derive(Default)]
pub struct ShopQuery;

#[Object]
impl ShopQuery {
    /// Shop items on sale now, by sort order (ADR 0016). Public; signed in, `owned` says whether
    /// you own everything in each. With `all: true`, every item that isn't deleted, hidden and
    /// scheduled ones too (needs `shop.manage`).
    async fn shop_items(&self, ctx: &Context<'_>, all: Option<bool>) -> Result<Vec<ShopItem>> {
        shop::items(state(ctx), caller_opt(ctx), all.unwrap_or(false))
            .await
            .map_err(api_error)
    }

    /// The layout of the shop page (ADR 0119): rows of items on top, every other item under them.
    /// Null until staff saved one. Public, with only the items on sale now; blocks and rows with
    /// none are left out. With `all: true`, hidden and scheduled items too (needs the same
    /// permissions as `shopItems(all: true)`).
    async fn shop_layout(
        &self,
        ctx: &Context<'_>,
        all: Option<bool>,
    ) -> Result<Option<ShopLayout>> {
        shop::shop_layout(state(ctx), caller_opt(ctx), all.unwrap_or(false))
            .await
            .map_err(api_error)
    }

    /// One shop item: on sale for everyone; any, deleted ones too, with `shop.manage`.
    async fn shop_item(&self, ctx: &Context<'_>, id: String) -> Result<Option<ShopItem>> {
        shop::item(state(ctx), caller_opt(ctx), &id)
            .await
            .map_err(api_error)
    }

    /// Where the shop stands (ADR 0076): whether staff paused it (no new checkouts; items stay
    /// listed, subscriptions and codes aren't affected), and the banner to show at the top of
    /// the shop now, if any. Public.
    async fn shop_status(&self, ctx: &Context<'_>) -> Result<ShopStatus> {
        shop::shop_status(state(ctx)).await.map_err(api_error)
    }

    /// The shop's pause switch and banner as saved, with who changed them last. Needs
    /// `shop.manage` or `shop.status`.
    async fn shop_settings(&self, ctx: &Context<'_>) -> Result<ShopSettings> {
        let caller = caller(ctx)?;
        shop::shop_settings(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// Orders you bought, and gifts you got once paid (without what the buyer paid), newest
    /// first. `perPage` is 1 to 100, default 50.
    async fn my_orders(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<OrderPage> {
        let caller = caller(ctx)?;
        shop::my_orders(state(ctx), caller, page, per_page)
            .await
            .map_err(api_error)
    }

    /// One order, for its buyer, its recipient (once paid, without what the buyer paid), or
    /// `shop.orders`. Poll it after `startCheckout` until it is `PAID`. The recipient of gifts in
    /// someone else's cart sees it as a gift to them, with only their lines.
    async fn order(&self, ctx: &Context<'_>, id: String) -> Result<Option<Order>> {
        let caller = caller(ctx)?;
        shop::order(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Where the gift lines of a cart stand before checkout (ADR 0074): for each line with a
    /// `recipientId`, in the order given, whether that account can get a gift and whether it owns
    /// the item already. Lines for yourself are left out. At most 25 lines (`cart_too_large`).
    async fn cart_gift_check(
        &self,
        ctx: &Context<'_>,
        lines: Vec<CartLine>,
    ) -> Result<Vec<CartGiftCheck>> {
        let caller = caller(ctx)?;
        shop::cart_gift_check(state(ctx), caller, &lines)
            .await
            .map_err(api_error)
    }

    /// Every order, newest first; narrow by status, account (bought or received) and item.
    /// Needs `shop.orders`, or `billing.view` narrowed to one account (without the staff notes:
    /// refund reasons and rejections, and why an item couldn't be given). `perPage` is 1 to 100,
    /// default 50.
    #[allow(clippy::too_many_arguments)]
    async fn orders(
        &self,
        ctx: &Context<'_>,
        status: Option<OrderStatus>,
        account_id: Option<String>,
        item_id: Option<String>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<OrderPage> {
        let caller = caller(ctx)?;
        shop::orders(
            state(ctx),
            caller,
            status,
            account_id.as_deref(),
            item_id.as_deref(),
            page,
            per_page,
        )
        .await
        .map_err(api_error)
    }

    /// Your renewing subscription (ADR 0049): whether subscribing is set up, where it stands,
    /// how long the paid time runs and when it renews. Poll it after `startSubscriptionCheckout`
    /// until `state` is `ACTIVE`. With `accountId`, that of an account you edit with
    /// `BILLING_SUBSCRIPTION` or `BILLING_PAYMENT` (ADR 0014); `forbidden` otherwise. Everything
    /// about your subscription works on the website only: with a token it is `website_only`.
    async fn my_subscription(
        &self,
        ctx: &Context<'_>,
        account_id: Option<String>,
    ) -> Result<SubscriptionBilling> {
        let caller = caller(ctx)?;
        subscription::billing(state(ctx), caller, account_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Gifted subscriptions you got that gave you time, newest first (ADR 0053): kind, when its
    /// days run, and who gave it (null for an anonymous gift, which never names its buyer).
    /// `limit` 1 to 50, default 20 (`bad_limit`).
    #[graphql(
        complexity = "10 + (limit.unwrap_or(20).clamp(1, 50) as usize).div_ceil(10) * (10 + child_complexity)"
    )]
    async fn my_received_gifts(
        &self,
        ctx: &Context<'_>,
        limit: Option<i32>,
    ) -> Result<Vec<ReceivedGift>> {
        let caller = caller(ctx)?;
        subscription_gifts::received(state(ctx), caller, limit)
            .await
            .map_err(api_error)
    }

    /// Gifted subscriptions you bought, newest first, pending ones too. Poll it after
    /// `startGiftCheckout` until the gift is `PAID`. `limit` 1 to 50, default 20 (`bad_limit`).
    #[graphql(
        complexity = "10 + (limit.unwrap_or(20).clamp(1, 50) as usize).div_ceil(10) * (10 + child_complexity)"
    )]
    async fn my_sent_gifts(&self, ctx: &Context<'_>, limit: Option<i32>) -> Result<Vec<SentGift>> {
        let caller = caller(ctx)?;
        subscription_gifts::sent(state(ctx), caller, limit)
            .await
            .map_err(api_error)
    }

    /// Redeem code batches, newest first. Needs `codes.manage`. The codes themselves are shown
    /// only once, by `createCodeBatch`. `perPage` is 1 to 100, default 50.
    async fn code_batches(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<CodeBatchPage> {
        let caller = caller(ctx)?;
        codes::batches(state(ctx), caller, page, per_page)
            .await
            .map_err(api_error)
    }

    /// One redeem code batch, with its limits, window, note, subscription days and checkout
    /// gate (ADR 0047); null when there is none. Needs `codes.manage`.
    async fn code_batch(&self, ctx: &Context<'_>, id: String) -> Result<Option<CodeBatch>> {
        let caller = caller(ctx)?;
        codes::batch(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// The codes of a batch in the order they were made: each one's hint (a custom code in
    /// full, up to the last four characters of a generated one), uses, whether it is turned off, and
    /// whether `revealRedeemCodes` can show it (ADR 0059). Needs `codes.manage`. `perPage` is 1
    /// to 100, default 50.
    async fn redeem_codes(
        &self,
        ctx: &Context<'_>,
        batch_id: String,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<RedeemCodeEntryPage> {
        let caller = caller(ctx)?;
        codes::codes(state(ctx), caller, &batch_id, page, per_page)
            .await
            .map_err(api_error)
    }

    /// Who redeemed a batch's codes, newest first, with checkouts open now (`PENDING`). Needs
    /// `codes.manage`. `perPage` is 1 to 100, default 50.
    async fn code_redemptions(
        &self,
        ctx: &Context<'_>,
        batch_id: String,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<CodeRedemptionPage> {
        let caller = caller(ctx)?;
        codes::redemptions(state(ctx), caller, &batch_id, page, per_page)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct ShopMutation;

#[Object]
impl ShopMutation {
    /// Make a shop item: a bundle of 1 to 10 badges and paints, and days of subscription if it is
    /// to give some (ADR 0117). Needs `shop.manage`, and `subscriptions.grant` with days. Audited.
    async fn create_shop_item(&self, ctx: &Context<'_>, input: ShopItemInput) -> Result<ShopItem> {
        let caller = caller(ctx)?;
        shop::create_item(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Replace every field of a shop item. Orders made already keep their price and what they sell.
    /// Needs `shop.manage`; setting its subscription days, or the price of an item that has some,
    /// `subscriptions.grant` too. Audited.
    async fn update_shop_item(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: ShopItemInput,
    ) -> Result<ShopItem> {
        let caller = caller(ctx)?;
        shop::update_item(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Delete a shop item: never listed or sold again; its orders stay. False when there was
    /// none. Needs `shop.manage`. Audited.
    async fn delete_shop_item(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        shop::delete_item(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Put the shop's items in order: the first leads the shop, and the shelves (bundles, paints,
    /// badges) come in the order their first items do. Items left out go last, in the order they
    /// had. At most 1,000 IDs, each once. Returns every item in its order. Needs `shop.manage` or
    /// `shop.items_arrange`. Audited.
    async fn arrange_shop_items(
        &self,
        ctx: &Context<'_>,
        ids: Vec<String>,
    ) -> Result<Vec<ShopItem>> {
        let caller = caller(ctx)?;
        shop::arrange_items(state(ctx), caller, &ids)
            .await
            .map_err(api_error)
    }

    /// Save the layout of the shop page and the order of all its items, both or neither (ADR
    /// 0119). Items that were deleted are left out, and so are blocks and rows left without any.
    /// `bad_layout`, `bad_order`; `layout_changed` when someone saved since `version`, and then
    /// nothing changes. Returns the whole layout with its new version. Needs `shop.manage` or
    /// `shop.items_arrange`. Audited.
    async fn save_shop_layout(
        &self,
        ctx: &Context<'_>,
        input: ShopLayoutInput,
    ) -> Result<ShopLayout> {
        let caller = caller(ctx)?;
        shop::save_shop_layout(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Pause or resume the shop (ADR 0076): while paused, `startCheckout` and
    /// `startCartCheckout` answer `shop_paused`; checkouts made before are still fulfilled when
    /// paid, and subscriptions and codes aren't affected. Needs `shop.manage` or `shop.status`. Audited.
    async fn set_shop_paused(&self, ctx: &Context<'_>, paused: bool) -> Result<ShopSettings> {
        let caller = caller(ctx)?;
        shop::set_shop_paused(state(ctx), caller, paused)
            .await
            .map_err(api_error)
    }

    /// Save the banner at the top of the shop page, or remove it with `input` null (ADR 0076):
    /// one line, an optional link, a tone, on or off, and an optional start and end. Changing
    /// its text, link or tone raises its `version`, so it shows again to people who dismissed
    /// it. `bad_text`, `bad_link`, `bad_time`. Needs `shop.manage` or `shop.status`. Audited.
    async fn set_shop_banner(
        &self,
        ctx: &Context<'_>,
        input: Option<ShopBannerInput>,
    ) -> Result<ShopSettings> {
        let caller = caller(ctx)?;
        shop::set_shop_banner(state(ctx), caller, input.as_ref())
            .await
            .map_err(api_error)
    }

    /// Start buying an item for yourself, or as a gift with `recipient`. Answers the checkout of
    /// the payment provider in use (`provider`) to open; the order turns `PAID`
    /// once the provider confirms. Stripe's page can't be framed: go to it. Through Polar, an item without a Polar product of its own is
    /// sold as a one-off product made for the order (ADR 0076). `checkout_unavailable` while that
    /// provider isn't set up or the item lacks a required price; `shop_paused` while staff pause
    /// the shop. Asking
    /// again for the same item and recipient within the hour hands out the same transaction
    /// (one pending order each); `checkout_busy` while another request is starting it.
    ///
    /// `idempotencyKey` (optional, a UUID the client makes once per purchase and sends again on
    /// a retry): a repeat within 24 hours answers what the first one did (as it was then; poll
    /// `order(id)` for where it stands) instead of starting another order.
    /// `idempotency_key_reused` when the key went with another item or recipient,
    /// `idempotency_in_progress` while the first is still running. A request that failed gives
    /// its key back.
    async fn start_checkout(
        &self,
        ctx: &Context<'_>,
        item_id: String,
        recipient: Option<Recipient>,
        idempotency_key: Option<String>,
    ) -> Result<Checkout> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let request = serde_json::json!({ "itemId": item_id.trim(), "recipient": recipient });
        idempotency::once(
            state,
            caller,
            idempotency::op::START_CHECKOUT,
            idempotency_key.as_deref(),
            request,
            || shop::start_checkout(state, caller, &item_id, recipient.as_ref()),
        )
        .await
        .map_err(api_error)
    }

    /// Start paying for a cart: up to 25 lines in one currency, paid at once through the payment
    /// provider (ADR 0073). Each line in `lines` is an item for yourself, or a gift with `recipientId` (ADR
    /// 0074); the same item may be in it once per person. `itemIds` (deprecated, the first form)
    /// are lines for yourself, put before `lines`. Prices come from the items. Answers the
    /// checkout to open, like `startCheckout`; the order (with `cart` and `lines`, each with its
    /// recipient) turns `PAID` once the provider confirms, and each line goes to its recipient. Asking
    /// again for the same cart within the hour hands out the same checkout; another cart replaces
    /// the pending one. `cart_empty`, `cart_too_large`, `cart_duplicate` (an item twice for one
    /// person), `cart_mixed_currency`; `self_gift` for a gift naming yourself;
    /// `recipient_not_found` when a recipient can't get a gift, or no longer has the login sent as
    /// `recipientLogin` (`unavailable` when that can't be checked right now); `item_unavailable`, `sold_out`
    /// and `already_owned` (by you or by the recipient) name the item; `checkout_unavailable`
    /// without Polar or Stripe; `shop_paused` while staff pause the shop.
    ///
    /// `idempotencyKey`: as for `startCheckout`, for the same lines.
    async fn start_cart_checkout(
        &self,
        ctx: &Context<'_>,
        #[graphql(
            deprecation = "Use `lines`; an item ID here is a line for yourself.",
            default
        )]
        item_ids: Vec<String>,
        #[graphql(default)] lines: Vec<CartLine>,
        idempotency_key: Option<String>,
    ) -> Result<Checkout> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let lines = shop::cart_lines_of(&item_ids, &lines);
        let request = serde_json::json!({
            "lines": lines
                .iter()
                .map(|l| {
                    let mut line = serde_json::json!({
                        "itemId": l.item_id.trim(),
                        "recipientId": l.recipient_id.as_deref().map(str::trim).filter(|r| !r.is_empty()),
                    });
                    // Only when sent: a line without it hashes as it always did.
                    let shown = shown_login(l.recipient_platform, l.recipient_login.as_deref());
                    if let Some((platform, login)) = shown {
                        line["recipientLogin"] = serde_json::json!([platform, login]);
                    }
                    line
                })
                .collect::<Vec<_>>(),
        });
        idempotency::once(
            state,
            caller,
            idempotency::op::START_CART_CHECKOUT,
            idempotency_key.as_deref(),
            request,
            || shop::start_cart_checkout(state, caller, &lines),
        )
        .await
        .map_err(api_error)
    }

    /// Refund one item of a paid cart order (ADR 0073): asks the provider that took it to refund that item's price
    /// (its tax share comes with it) and takes back only its cosmetics (those no other item of the
    /// order, other order, code or staff grant covers). The order turns `REFUNDED` when its last
    /// item is. `already_refunded`, `refund_in_progress` (tried again after 10 minutes),
    /// `not_refundable`, `refund_unavailable` while that provider isn't set up, `refund_failed` when it says no
    /// (nothing changed), `own_account` for what you bought yourself. Needs `shop.refund`. Audited.
    async fn refund_order_line(
        &self,
        ctx: &Context<'_>,
        order_id: String,
        line_id: String,
        reason: String,
    ) -> Result<Order> {
        let caller = caller(ctx)?;
        shop::refund_order_line(state(ctx), caller, &order_id, &line_id, &reason)
            .await
            .map_err(api_error)
    }

    /// Refund a paid order: asks the provider it was paid through for a full
    /// refund when it is set up, and takes the
    /// cosmetics back at once (only those no other paid order, code or staff grant covers).
    /// `already_refunded` when the provider says it was refunded already; `refund_in_progress` while
    /// another refund of it runs (it may be tried again after 10 minutes); `refund_unavailable`
    /// when the order has a provider transaction and the provider isn't set up; `own_account`
    /// for what you bought yourself. Needs `shop.refund`. Audited.
    async fn refund_order(&self, ctx: &Context<'_>, id: String, reason: String) -> Result<Order> {
        let caller = caller(ctx)?;
        shop::refund_order(state(ctx), caller, &id, &reason)
            .await
            .map_err(api_error)
    }

    /// Refund one payment of the renewing subscription in full through the provider that took it (`polarOrderId`
    /// from `subscriptionPayments` on `user`), with a reason for the trail (1 to 500 characters).
    /// Only asks the provider: the payment reads `REFUND_REQUESTED` until its webhook confirms it,
    /// which ends the subscription at once and stops it renewing. `already_refunded` once it is
    /// refunded; `refund_in_progress` while a refund of it is under way; `not_refundable` for a
    /// one-time order's payment (use `refundOrder`); `refund_unavailable` while that provider isn't
    /// set up; `refund_failed` when it says no (nothing changed); `own_account`
    /// for what you bought yourself. Needs `subscriptions.refund`. Audited.
    async fn refund_subscription_payment(
        &self,
        ctx: &Context<'_>,
        polar_order_id: String,
        reason: String,
    ) -> Result<cyex_tv_shared::model::SubscriptionPayment> {
        let caller = caller(ctx)?;
        subscription::refund_payment(state(ctx), caller, &polar_order_id, &reason)
            .await
            .map_err(api_error)
    }

    /// Give an account days of the subscription with no payment and no checkout (ADR 0055): 1 to
    /// 3650 days, added after any time the account has, with a reason for the trail (1 to 500
    /// characters). The subscriber rewards it then qualifies for are given at once.
    /// `subscription_limit_reached` when the account would have more than ten years queued,
    /// `own_account` for your own unless you are the owner. Needs `subscriptions.grant`. Audited.
    async fn grant_subscription(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        days: i32,
        reason: String,
    ) -> Result<cyex_tv_shared::model::AccountSubscription> {
        let caller = caller(ctx)?;
        subscription::grant_days(state(ctx), caller, &account_id, days, &reason)
            .await
            .map_err(api_error)
    }

    /// Start the renewing subscription, monthly (the default) or yearly: answers the
    /// payment provider's checkout to open: Polar's in an overlay or as a page, Stripe's as a page
    /// (it can't be framed). The paid time is added when the provider confirms the first
    /// payment, and again at each renewal. `subscription_unavailable` while no plan is set up,
    /// `plan_unavailable` for a plan that isn't, `already_subscribed` while one renews (or is
    /// past due). With `ownerId`, for an account you edit with `BILLING_SUBSCRIPTION` and
    /// `BILLING_PAYMENT` (the card given at checkout becomes the account's); audited.
    /// `website_only` with a token.
    async fn start_subscription_checkout(
        &self,
        ctx: &Context<'_>,
        #[graphql(default_with = "SubscriptionPlan::Monthly")] plan: SubscriptionPlan,
        owner_id: Option<String>,
    ) -> Result<SubscriptionCheckout> {
        let caller = caller(ctx)?;
        subscription::start(state(ctx), caller, plan, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Gift someone a month (30 days) or a year (365 days) of the subscription, paid once
    /// through the payment provider (ADR 0053): answers its checkout to open (Stripe's as a page),
    /// with `giftId`. The days are added after any time the recipient has once the provider
    /// confirms the payment; poll
    /// `mySentGifts`. With `anonymous` the recipient never sees who gave it (staff can).
    /// `gift_unavailable` while that gift isn't set up; `self_gift` for yourself;
    /// `recipient_not_found` for an account that can't get one. Send the platform and login you
    /// showed for them as `recipientPlatform` and `recipientLogin`: the gift is then only sold while
    /// that login is still theirs, else `recipient_not_found` (`unavailable` when that can't be
    /// checked right now). `gift_limit_reached` when
    /// they have ten years queued; `too_many_open_gifts` with three checkouts open. The same
    /// recipient, kind and anonymity again while its checkout is open hands out that checkout.
    /// `website_only` with a token.
    async fn start_gift_checkout(
        &self,
        ctx: &Context<'_>,
        recipient_id: String,
        kind: GiftKind,
        #[graphql(default = false)] anonymous: bool,
        recipient_platform: Option<Platform>,
        recipient_login: Option<String>,
    ) -> Result<SubscriptionCheckout> {
        let caller = caller(ctx)?;
        let shown = shown_login(recipient_platform, recipient_login.as_deref());
        subscription_gifts::start_gift(state(ctx), caller, &recipient_id, shown, kind, anonymous)
            .await
            .map_err(api_error)
    }

    /// Refund a gifted subscription in full through the provider that took it (`id` from
    /// `subscriptionGifts` on `user`), with a reason for the trail (1 to 500 characters). Only
    /// asks the provider: the gift reads refunded once its webhook confirms it, which takes the
    /// recipient's gifted days back. `no_gift` for a gift that doesn't exist or was never paid;
    /// `already_refunded`; `refund_in_progress` while a refund of it is under way;
    /// `refund_unavailable` while that provider isn't set up; `refund_failed` when it says no (nothing
    /// changed); `own_account` for what you bought yourself. Needs `subscriptions.refund`. Audited.
    async fn refund_subscription_gift(
        &self,
        ctx: &Context<'_>,
        gift_id: String,
        reason: String,
    ) -> Result<cyex_tv_shared::model::StaffGift> {
        let caller = caller(ctx)?;
        subscription_gifts::refund_gift(state(ctx), caller, &gift_id, &reason)
            .await
            .map_err(api_error)
    }

    /// Stop the subscription renewing at the end of the paid time; what was paid for stays.
    /// `no_subscription` when none renews. With `ownerId`, an account you edit with
    /// `BILLING_SUBSCRIPTION`; audited. `website_only` with a token.
    async fn cancel_subscription(
        &self,
        ctx: &Context<'_>,
        owner_id: Option<String>,
    ) -> Result<SubscriptionBilling> {
        let caller = caller(ctx)?;
        subscription::set_cancel(state(ctx), caller, true, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Take a cancelled subscription back before its paid time ends. `no_subscription` when
    /// none is live. With `ownerId`, an account you edit with `BILLING_SUBSCRIPTION`; audited.
    /// `website_only` with a token.
    async fn resume_subscription(
        &self,
        ctx: &Context<'_>,
        owner_id: Option<String>,
    ) -> Result<SubscriptionBilling> {
        let caller = caller(ctx)?;
        subscription::set_cancel(state(ctx), caller, false, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Switch between the monthly and the yearly plan at the next renewal: nothing is charged
    /// or credited now and the paid time stays whole. Choosing the plan you have takes a
    /// scheduled switch back. `no_subscription` when none renews; `subscription_canceling`
    /// (resume first); `subscription_past_due`; `plan_unavailable` when that plan isn't set up.
    /// With `ownerId`, an account you edit with `BILLING_SUBSCRIPTION`; audited. `website_only`
    /// with a token.
    async fn change_subscription_plan(
        &self,
        ctx: &Context<'_>,
        plan: SubscriptionPlan,
        owner_id: Option<String>,
    ) -> Result<SubscriptionBilling> {
        let caller = caller(ctx)?;
        subscription::change_plan(state(ctx), caller, plan, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Take a scheduled plan switch back, so the plan stays as it is. Nothing happens when none
    /// is scheduled. Same errors as `changeSubscriptionPlan`, and the same `ownerId`.
    async fn keep_subscription_plan(
        &self,
        ctx: &Context<'_>,
        owner_id: Option<String>,
    ) -> Result<SubscriptionBilling> {
        let caller = caller(ctx)?;
        subscription::keep_plan(state(ctx), caller, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Move the subscription to the provider that sells now (ADR 0105): answers its checkout to
    /// open, for the plan the account has (or has scheduled). It charges nothing until the time
    /// already paid for ends; once it is finished the old subscription is ended where it was, and
    /// the paid time stays. `no_subscription` when none renews; `move_unavailable` when it is
    /// there already or in a free trial; `move_too_late` with less than three days of paid time
    /// left; `subscription_past_due`; `trial_too_long` with more time left than the new provider
    /// starts with; `checkout_open` while another subscription checkout can't be closed. With
    /// `ownerId`, an account you edit with `BILLING_SUBSCRIPTION` and `BILLING_PAYMENT`; audited.
    async fn move_subscription(
        &self,
        ctx: &Context<'_>,
        owner_id: Option<String>,
    ) -> Result<SubscriptionCheckout> {
        let caller = caller(ctx)?;
        subscription::move_over(state(ctx), caller, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// A link to the payment provider's customer portal: payment method and invoices. Open it in a new tab.
    /// `no_subscription` before the first payment. With `ownerId`, an account you edit with
    /// `BILLING_PAYMENT` and `BILLING_SUBSCRIPTION`: the portal changes the card and the
    /// subscription alike. Audited. `website_only` with a token.
    async fn subscription_portal(
        &self,
        ctx: &Context<'_>,
        owner_id: Option<String>,
    ) -> Result<String> {
        let caller = caller(ctx)?;
        subscription::portal(state(ctx), caller, owner_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Redeem a code (case, spaces and dashes don't matter). Wrong codes lock you out for a
    /// while after a few tries (`locked_out`). A code that starts a free trial of the subscription
    /// is redeemed on the website (`website_only` with a token). Each cosmetic it gives sends a `cosmetic.granted`
    /// notification (`source` `code`). A code may also give days of subscription
    /// (`subscriptionDays`, added after a running one). A code that starts a trial gives nothing yet:
    /// it answers `checkout` (open it like `startCheckout`'s) and holds your use until `heldUntil`, at
    /// most 2 hours (a Polar checkout's as long as it is open); the rewards come when the trial has
    /// started. Redeeming it again before then hands out the same checkout until the same time. After
    /// it the code is free for everyone, and neither you nor the code counts as used. `code_held` when
    /// every use left is held like this (ADR 0055, ADR 0110). Only the owner redeems codes of a batch they made
    /// (`own_code`).
    ///
    /// `idempotencyKey` (optional UUID, one per attempt, sent again on a retry): a repeat within
    /// 24 hours answers what the first redeem gave instead of `already_redeemed`.
    /// `idempotency_key_reused` when the key went with another code.
    async fn redeem_code(
        &self,
        ctx: &Context<'_>,
        code: String,
        idempotency_key: Option<String>,
    ) -> Result<RedeemResult> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let ip = ctx
            .data_opt::<crate::limits::ClientIp>()
            .map(|i| i.0.as_str());
        // Hashed, never stored: the same code however it was typed.
        let request = serde_json::json!({ "code": codes::normalize(&code) });
        idempotency::once(
            state,
            caller,
            idempotency::op::REDEEM_CODE,
            idempotency_key.as_deref(),
            request,
            || codes::redeem(state, caller, ip, &code),
        )
        .await
        .map_err(api_error)
    }

    /// Make a batch of 1 to 1000 redeem codes, or one custom code (`code`). The answer holds the
    /// codes in plain text; this is the only time generated codes are shown. A code gives any mix
    /// of a shop item, badges, paints, event sets and days of subscription, and may be
    /// checkout-gated (ADR 0047). Needs `codes.manage`. Audited.
    async fn create_code_batch(
        &self,
        ctx: &Context<'_>,
        input: CodeBatchInput,
    ) -> Result<CreatedCodeBatch> {
        let caller = caller(ctx)?;
        codes::create_batch(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Turn off every code of a batch. Needs `codes.manage`. Audited.
    async fn disable_code_batch(&self, ctx: &Context<'_>, id: String) -> Result<CodeBatch> {
        let caller = caller(ctx)?;
        codes::disable_batch(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Turn a disabled batch's codes back on (codes turned off one by one stay off). Needs
    /// `codes.manage`. Audited.
    async fn enable_code_batch(&self, ctx: &Context<'_>, id: String) -> Result<CodeBatch> {
        let caller = caller(ctx)?;
        codes::enable_batch(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Delete a disabled batch for good, with its codes and the list of who used them. Badges,
    /// paints, event sets and subscription days people got from it stay theirs. `codes_active`
    /// when the batch isn't disabled. Checkouts still open for its codes are closed.
    /// Needs `codes.delete` (not part of `codes.manage`). Audited.
    async fn delete_code_batch(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        codes::delete_batch(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// A page of a batch's codes in full, in the order of `redeemCodes` (ADR 0059): generated
    /// codes made since they are kept sealed with the server key; `code` is null for older ones.
    /// Needs `codes.reveal` (not part of `codes.manage`). `reveal_unavailable` (503) when the
    /// server has no codes key. `perPage` is 1 to 100, default 50. Audited.
    async fn reveal_redeem_codes(
        &self,
        ctx: &Context<'_>,
        batch_id: String,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<RevealedCodePage> {
        let caller = caller(ctx)?;
        codes::reveal(state(ctx), caller, &batch_id, page, per_page)
            .await
            .map_err(api_error)
    }

    /// Turn one code off (revoke it) or back on, by its ID from `redeemCodes`. What it gave
    /// stays given. Needs `codes.manage`. Audited.
    async fn set_redeem_code_disabled(
        &self,
        ctx: &Context<'_>,
        id: String,
        disabled: bool,
    ) -> Result<RedeemCodeEntry> {
        let caller = caller(ctx)?;
        codes::set_code_disabled(state(ctx), caller, &id, disabled)
            .await
            .map_err(api_error)
    }
}
