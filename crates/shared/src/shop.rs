//! The cosmetics shop and redeem codes (ADR 0016), in the API's shapes. Re-exported from `model`.
//! Payments go through cyex.tv's own Stripe or Polar account; no card data ever reaches cyex.tv.

use serde::{Deserialize, Serialize};

use crate::cosmetics::{Badge, Paint};
use crate::model::{AccountSummary, Platform};

/// Something staff sell: one or more badges and paints as a bundle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopItem {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The displayed price in cents. The checkout provider determines the amount charged.
    pub price_cents: u32,
    /// ISO 4217, for example `EUR`.
    pub currency: String,
    /// The Polar product it is sold as (a UUID), set on items from before ADR 0076. Only for
    /// holders of `shop.manage`; null for everyone else. Null: each checkout makes a one-off
    /// Polar product of its own.
    pub polar_product_id: Option<String>,
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
    /// Days of the subscriber plan it gives with its cosmetics, after any time the recipient has;
    /// null: none.
    #[serde(default)]
    pub subscription_days: Option<u32>,
    /// On sale from (RFC 3339); none: already.
    pub active_from: Option<String>,
    /// On sale until (RFC 3339); none: no end.
    pub active_to: Option<String>,
    /// Most copies sold; none: no limit.
    pub stock_limit: Option<u32>,
    /// Copies left (pending checkouts of the last hour hold one each); none: no limit.
    pub stock_left: Option<u32>,
    /// Listed in the public shop (still only while on sale).
    pub visible: bool,
    /// Lower first.
    pub sort_order: i32,
    /// Can be bought now: visible, on sale, in stock, has cosmetics.
    pub available: bool,
    /// The caller owns every cosmetic in it (always false signed out). They can still gift it.
    pub owned: bool,
    /// Deleted: only staff see it, in lists with `all: true`.
    pub deleted: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// A whole item: `createShopItem` makes one, `updateShopItem` replaces every field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "ShopItemInput"))]
pub struct ShopItemInput {
    /// 1 to 64 characters.
    pub name: String,
    /// Up to 500 characters; new lines allowed.
    pub description: Option<String>,
    /// 0 to 100000 (1000.00).
    pub price_cents: u32,
    /// ISO 4217, default `EUR`.
    pub currency: Option<String>,
    /// Optional, for items from before ADR 0076: the Polar product (a UUID) to sell it as.
    /// Without one (the normal case), each Polar checkout makes a one-off product of its own.
    pub polar_product_id: Option<String>,
    /// 1 to 10 cosmetics in all.
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub badge_ids: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub paint_ids: Vec<String>,
    /// RFC 3339.
    pub active_from: Option<String>,
    /// RFC 3339, after `activeFrom`.
    pub active_to: Option<String>,
    /// 1 or more; none: no limit.
    pub stock_limit: Option<u32>,
    /// Days of the subscriber plan it gives with its cosmetics, 1 to 3650; none: no days. Setting
    /// them, or the price of an item that has them, also needs `subscriptions.grant`.
    #[serde(default)]
    pub subscription_days: Option<u32>,
    /// Default false.
    pub visible: Option<bool>,
    /// Lower first. Left out, a new item goes last and a changed one stays where it is
    /// (`arrangeShopItems` moves them).
    pub sort_order: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum OrderStatus {
    /// Checkout started, not paid yet.
    Pending,
    /// Paid; the recipient owns the cosmetics. Also while a staff refund is being sent to the provider.
    Paid,
    /// Refunded or charged back; the cosmetics were taken back.
    Refunded,
    /// Cancelled by the provider, not started there, or not paid within a day (a late payment is still
    /// taken).
    Failed,
}

impl OrderStatus {
    pub const ALL: [Self; 4] = [Self::Pending, Self::Paid, Self::Refunded, Self::Failed];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Paid => "paid",
            Self::Refunded => "refunded",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Order {
    pub id: String,
    /// Who paid. None once their account is gone.
    pub buyer: Option<AccountSummary>,
    /// Who got the cosmetics.
    pub recipient: Option<AccountSummary>,
    /// Bought for another account (decided at checkout; stays when either account is deleted).
    pub gift: bool,
    pub item_id: String,
    /// The item's name when it was bought.
    pub item_name: String,
    pub status: OrderStatus,
    /// The item's price when the checkout started, in cents. 0 when a gift's recipient (not its
    /// buyer) looks at it.
    pub amount_cents: u32,
    pub currency: String,
    /// The amount paid, tax included, in the lowest unit. Set once paid; null for a
    /// gift's recipient, like `paidCurrency` and `providerTransactionId`.
    pub paid_total_cents: Option<u64>,
    pub paid_currency: Option<String>,
    /// The payment provider.
    pub provider: String,
    /// The payment provider’s transaction ID.
    pub provider_transaction_id: Option<String>,
    pub refund_reason: Option<String>,
    pub created_at: String,
    pub paid_at: Option<String>,
    pub refunded_at: Option<String>,
    pub failed_at: Option<String>,
    /// When the provider rejected this order's refund after the cosmetics were taken back (RFC 3339):
    /// look at it by hand. Only for holders of `shop.orders`.
    pub refund_rejected_at: Option<String>,
    /// A cart order (ADR 0073): several items paid at once, listed in `lines`. `itemId` and
    /// `itemName` are then its first item and a summary.
    #[serde(default)]
    pub cart: bool,
    /// The items of a cart order, in the order they were added; empty for a one-item order.
    #[serde(default)]
    pub lines: Vec<OrderLine>,
    /// A one-item order that was paid after the last copy had gone: it gave nothing, and the
    /// payment goes back by itself. In a cart a line that gave nothing, for this or another reason,
    /// is `UNFULFILLED`.
    #[serde(default)]
    pub sold_out: bool,
}

/// Where one item of a cart order stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum OrderLineStatus {
    /// The order isn't paid yet (or failed).
    Pending,
    /// Paid; its cosmetics were given. Also while a staff refund of it is being sent.
    Granted,
    /// Paid, but nothing could be given (its cosmetics are gone, or were owned by then): staff
    /// refund it. An item that had sold out by then is refunded by itself.
    Unfulfilled,
    /// Refunded; its cosmetics were taken back.
    Refunded,
}

/// One item of a cart order, at its price when the checkout started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OrderLine {
    pub id: String,
    pub item_id: String,
    /// The item's name when it was bought.
    pub item_name: String,
    /// The item's price when the checkout started, in cents (before tax).
    pub amount_cents: u32,
    pub status: OrderLineStatus,
    /// Why it couldn't be given (`item_empty`, `owned_already`, `recipient_gone`,
    /// `recipient_deleted`, `sold_out`). Only for holders of `shop.orders`.
    pub unfulfilled_reason: Option<String>,
    /// Staff note. Only for holders of `shop.orders`.
    pub refund_reason: Option<String>,
    pub refunded_at: Option<String>,
    /// Who got (or gets) the line's cosmetics (ADR 0074): the buyer, or the account it is a gift
    /// for. None once that account is gone.
    #[serde(default)]
    pub recipient: Option<AccountSummary>,
    /// A gift for another account (decided at checkout; stays when either account is deleted).
    #[serde(default)]
    pub gift: bool,
}

/// One line of a cart to pay for (ADR 0074): an item, for yourself or as a gift.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "CartLineInput"))]
pub struct CartLine {
    pub item_id: String,
    /// The account it is a gift for (its ID, as the people search gives it); none: for yourself.
    pub recipient_id: Option<String>,
    /// The platform of `recipientLogin`.
    #[serde(default)]
    pub recipient_platform: Option<Platform>,
    /// The login you showed for the recipient. With it and `recipientPlatform` the gift is only sold
    /// while that login is still theirs, else `recipient_not_found`. Not read by `cartGiftCheck`.
    #[serde(default)]
    pub recipient_login: Option<String>,
}

/// Whether a gift line of a cart can be paid for now (ADR 0074), as `cartGiftCheck` answers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CartGiftCheck {
    pub item_id: String,
    pub recipient_id: String,
    /// The recipient as they show now; null when they can't receive gifts.
    pub recipient: Option<AccountSummary>,
    /// False for an account that can't receive gifts (gone, deleted or blocked, or yourself).
    pub can_receive: bool,
    /// The recipient owns every cosmetic of the item already (or has "all cosmetics").
    pub owned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OrderPage {
    pub items: Vec<Order>,
    pub total: u64,
}

/// The result of `startCheckout`. Open `checkoutUrl` in the provider’s overlay or as a page;
/// Stripe’s can’t be framed, so go to it. For Polar and Stripe, `transactionId` is the checkout ID. Poll `order(id)` until the provider’s
/// webhook confirms payment and the order turns `PAID`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Checkout {
    pub order: Order,
    pub transaction_id: String,
    /// The hosted checkout link, when available.
    pub checkout_url: Option<String>,
    /// The checkout environment, `sandbox` or `production`.
    pub environment: String,
    /// The provider handling this payment: `polar` or `stripe`.
    pub provider: String,
}

/// How the shop banner looks (ADR 0076).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum ShopBannerTone {
    Neutral,
    Info,
    Warning,
}

impl ShopBannerTone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Info => "info",
            Self::Warning => "warning",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "neutral" => Self::Neutral,
            "warning" => Self::Warning,
            _ => Self::Info,
        }
    }
}

/// The banner staff put at the top of the shop page (ADR 0076).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopBanner {
    /// One line, 1 to 200 characters. Plain text.
    pub text: String,
    /// An `https://` address or a path on cyex.tv (`/shop`).
    pub link_url: Option<String>,
    pub tone: ShopBannerTone,
    /// Goes up whenever the text, link or tone changes: a banner dismissed at an older version
    /// shows again.
    pub version: u32,
    /// Switched on by staff (it still shows only between `startsAt` and `endsAt`).
    pub enabled: bool,
    /// RFC 3339; none: already.
    pub starts_at: Option<String>,
    /// RFC 3339; none: no end.
    pub ends_at: Option<String>,
}

/// Where the shop stands, for everyone (`shopStatus`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopStatus {
    /// Staff paused the shop: no new checkouts (one item or cart; `shop_paused`). The items are
    /// still listed; subscriptions and codes aren't affected.
    pub paused: bool,
    /// The banner to show at the top of the shop now, or null (none, off, or outside its times).
    pub banner: Option<ShopBanner>,
    /// The payment provider new checkouts go to: `polar` or `stripe`.
    #[serde(default = "polar")]
    pub provider: String,
}

/// The shop's settings, for staff with `shop.manage` or `shop.status` (`shopSettings`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopSettings {
    pub paused: bool,
    /// Since when it is paused (RFC 3339).
    pub paused_at: Option<String>,
    /// The banner as saved (shown or not); null when there is none.
    pub banner: Option<ShopBanner>,
    /// The banner shows on the shop page right now.
    pub banner_live: bool,
    pub updated_at: Option<String>,
    pub updated_by: Option<AccountSummary>,
}

/// The shop banner, as staff write it (`setShopBanner`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "ShopBannerInput"))]
pub struct ShopBannerInput {
    /// One line, 1 to 200 characters.
    pub text: String,
    /// An `https://` address or a path on cyex.tv; empty for none.
    pub link_url: Option<String>,
    /// Default `INFO`.
    pub tone: Option<ShopBannerTone>,
    /// Default true.
    pub enabled: Option<bool>,
    /// RFC 3339.
    pub starts_at: Option<String>,
    /// RFC 3339, in the future and after `startsAt`.
    pub ends_at: Option<String>,
}

/// How the items in no row of the shop page stand under the rows (ADR 0119).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum ShopRest {
    /// On a shelf for each kind: bundles, paints, badges.
    Shelves,
    /// Together in one grid.
    Grid,
}

/// How tall a row of the shop page is (ADR 0119).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum ShopRowHeight {
    Small,
    Medium,
    Large,
}

/// The shop page as staff laid it out (ADR 0119): rows on top, every other item under them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopLayout {
    /// Goes up by one with every save. `saveShopLayout` names the version it started from.
    pub version: i32,
    /// How the items in no row are shown.
    pub rest: ShopRest,
    /// From top to bottom.
    pub rows: Vec<ShopLayoutRow>,
}

/// One row of the shop page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopLayoutRow {
    pub height: ShopRowHeight,
    /// From left to right, 1 to 4.
    pub blocks: Vec<ShopLayoutBlock>,
}

/// One item, or a group of items, in a row of the shop page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShopLayoutBlock {
    /// In percent of the row, 20 to 100. The widths of a row add up to less than 100 when a block
    /// was left out because none of its items are shown.
    pub width: i32,
    /// How many items stand side by side, 1 to 4.
    pub columns: i32,
    /// Items on sale now; with `all: true`, hidden and scheduled ones too.
    pub item_ids: Vec<String>,
}

/// The whole layout of the shop page and the order of its items (`saveShopLayout`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "ShopLayoutInput"))]
pub struct ShopLayoutInput {
    /// The version this started from; 0 when none was saved yet.
    pub version: i32,
    /// How the items in no row are shown.
    pub rest: ShopRest,
    /// Up to 50, from top to bottom. An item can be in one block only.
    pub rows: Vec<ShopLayoutRowInput>,
    /// The items in the shop's order, as `arrangeShopItems` takes them: 1 to 1,000 IDs, each once.
    pub order: Vec<String>,
}

/// One row of the layout to save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "ShopLayoutRowInput"))]
pub struct ShopLayoutRowInput {
    pub height: ShopRowHeight,
    /// 1 to 4, from left to right. Their widths add up to 100.
    pub blocks: Vec<ShopLayoutBlockInput>,
}

/// One block of a row to save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "ShopLayoutBlockInput"))]
pub struct ShopLayoutBlockInput {
    /// In percent of the row, a whole number from 20 to 100.
    pub width: i32,
    /// How many items stand side by side, 1 to 4.
    pub columns: i32,
    /// 1 to 12 item IDs.
    pub item_ids: Vec<String>,
}

/// What `startSubscriptionCheckout` gives: open `checkoutUrl`, Polar's in an overlay or as a page,
/// Stripe's as a page. The subscription starts when the provider's webhook says the first payment went through; poll
/// `mySubscription` until `state` is `ACTIVE`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriptionCheckout {
    /// The provider's checkout ID.
    pub transaction_id: String,
    /// For `polar`, open it in an overlay or as a page; for `stripe`, go to it.
    pub checkout_url: String,
    /// `polar` or `stripe`.
    pub provider: String,
    /// The gift this checkout pays for (`startGiftCheckout`); null for a subscription.
    #[serde(default)]
    pub gift_id: Option<String>,
}

/// The renewing plans (ADR 0053).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriptionPlan {
    #[default]
    Monthly,
    /// Renews every year; priced at ten months.
    Yearly,
}

/// A gifted subscription: one month (active 31 days) or one year (365 days, counted as 12 for
/// event gift goals). One-time payments; they never renew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum GiftKind {
    Month,
    Year,
}

/// A plan on offer, with the payment provider's price when it could be read (null: "price at checkout").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriptionOffer {
    pub plan: SubscriptionPlan,
    /// In the smallest unit of `currency`, before tax.
    pub price_cents: Option<i64>,
    pub currency: Option<String>,
}

/// A gift on offer, with the payment provider's price when it could be read (null: "price at checkout").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GiftOffer {
    pub kind: GiftKind,
    /// What it counts as for event gift goals: 1 or 12.
    pub months: u32,
    /// What it gives: 30 or 365.
    pub days: u32,
    pub price_cents: Option<i64>,
    pub currency: Option<String>,
}

/// Someone a gift names, as the site shows a person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GiftParty {
    pub id: String,
    pub display_name: String,
    pub login: String,
    pub platform: crate::model::Platform,
    pub avatar: Option<String>,
}

/// Where a gift's time stands, for its recipient.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum ReceivedGiftState {
    /// Its days are running now.
    Running,
    /// Its days start when the time before it ends.
    Queued,
    Ended,
    /// Refunded: its days were taken back.
    Refunded,
}

/// A gift you got (`myReceivedGifts`). An anonymous one never names its buyer here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ReceivedGift {
    pub id: String,
    pub kind: GiftKind,
    /// Who gave it; null when it is anonymous (or the buyer's account is gone).
    pub from: Option<GiftParty>,
    pub anonymous: bool,
    /// When its days start and end.
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub state: ReceivedGiftState,
}

/// Where a gift you bought stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum GiftStatus {
    /// Waiting for the payment.
    Pending,
    /// Paid: the recipient has the days.
    Paid,
    Refunded,
    /// The checkout ran out unpaid.
    Expired,
    /// Paid, but not what the checkout was for: nothing given; staff refund it.
    Mismatch,
    /// Paid, but the recipient's account is gone: nothing given; staff refund it.
    Undeliverable,
}

/// A gift you bought (`mySentGifts`): poll it after `startGiftCheckout` until it is `PAID`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SentGift {
    pub id: String,
    pub kind: GiftKind,
    /// Null when the recipient's account is gone.
    pub recipient: Option<GiftParty>,
    pub anonymous: bool,
    pub status: GiftStatus,
    pub created_at: String,
    pub paid_at: Option<String>,
    /// The payment provider's checkout ID (`startGiftCheckout`'s `transactionId`).
    pub checkout_id: String,
}

/// A gift as staff see it (`subscriptionGifts` on `user`): the buyer always, anonymous or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StaffGift {
    pub id: String,
    pub kind: GiftKind,
    pub buyer: Option<GiftParty>,
    pub recipient: Option<GiftParty>,
    pub anonymous: bool,
    pub status: GiftStatus,
    /// What was paid, tax included, in the smallest unit of `currency`; null until paid.
    pub amount_cents: Option<i64>,
    pub currency: Option<String>,
    /// Who takes the payment: `polar` or `stripe` (ADR 0104).
    #[serde(default = "polar")]
    pub provider: String,
    /// The provider's ID of the payment, whichever provider it is; null until paid.
    pub polar_order_id: Option<String>,
    pub checkout_id: String,
    pub created_at: String,
    pub paid_at: Option<String>,
    /// A staff refund was asked of the provider; it reads `REFUNDED` once its webhook says so.
    pub refund_requested_at: Option<String>,
    pub refunded_at: Option<String>,
}

/// Where the renewing subscription stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum BillingState {
    /// Never subscribed through the shop.
    None,
    /// Renews at the end of the paid time.
    Active,
    /// Cancelled: the paid time runs out and it doesn't renew. May be resumed until then.
    Canceling,
    /// The last renewal failed; the payment provider is retrying.
    PastDue,
    /// Over, or refunded.
    Ended,
}

/// The renewing subscription of an account (ADR 0049). The days it pays for are periods of the
/// subscriber plan like a redeem code's; this says whether it renews.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriptionBilling {
    /// Whether subscribing is set up (Polar or Stripe sells, with its key and a plan).
    pub available: bool,
    pub state: BillingState,
    /// When the paid time ends (any period, whatever gave it); null when none runs.
    pub paid_until: Option<String>,
    /// The payment provider's next renewal, while it renews: the day of the next charge. Free days
    /// put it off (ADR 0117).
    pub renews_at: Option<String>,
    /// When the next charge was due before free days put it off; null when they didn't.
    #[serde(default)]
    pub charge_moved_from: Option<String>,
    /// The day the next charge is being moved to while the payment provider hasn't confirmed it
    /// yet: until then `renewsAt` holds. Null when nothing is on its way.
    #[serde(default)]
    pub charge_moving_to: Option<String>,
    /// What the next charge takes in the currency's lowest unit, before tax, for the plan it is
    /// for; null when it isn't known.
    #[serde(default)]
    pub next_charge_cents: Option<i64>,
    #[serde(default)]
    pub next_charge_currency: Option<String>,
    /// Whether there is a customer at the payment provider to open the portal for.
    pub can_manage: bool,
    /// A free trial runs (ADR 0055): `renewsAt` is when the payment provider takes the first payment.
    #[serde(default)]
    pub trial: bool,
    /// The plan of the renewing subscription; null when there is none.
    #[serde(default)]
    pub plan: Option<SubscriptionPlan>,
    /// The plan the subscription switches to at its next renewal, while it renews and one is
    /// scheduled (`changeSubscriptionPlan`); null otherwise.
    #[serde(default)]
    pub next_plan: Option<SubscriptionPlan>,
    /// When that switch happens: the renewal.
    #[serde(default)]
    pub next_plan_at: Option<String>,
    /// Whether `moveSubscription` can move it to the provider that sells now (ADR 0105): it is
    /// paid through the earlier one and its paid time runs at least three more days.
    #[serde(default)]
    pub can_move: bool,
    /// It was moved and nothing has been paid at the new provider yet: `renewsAt` is when the
    /// first payment there is due.
    #[serde(default)]
    pub moved: bool,
    /// The plans set up, with their prices.
    #[serde(default)]
    pub offers: Vec<SubscriptionOffer>,
    /// The gifts set up, with their prices.
    #[serde(default)]
    pub gift_offers: Vec<GiftOffer>,
}

/// Where a payment of the renewing subscription stands, for staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionPaymentStatus {
    Paid,
    /// A staff refund was asked of the provider; it reads refunded once its webhook says so.
    RefundRequested,
    Refunded,
}

/// One payment of the renewing subscription (ADR 0049), as its provider took it: for staff, who can
/// refund it (`refundSubscriptionPayment`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriptionPayment {
    /// Who took the payment: `polar` or `stripe` (ADR 0104).
    #[serde(default = "polar")]
    pub provider: String,
    /// The provider's ID of the payment, whichever provider it is: what a refund names.
    pub polar_order_id: String,
    /// The provider's ID of the subscription, whichever provider it is.
    pub polar_subscription_id: String,
    /// What was paid, tax included, in the smallest unit of `currency`.
    pub amount_cents: i64,
    pub currency: String,
    /// The payment provider's reason: `subscription_create` (the first payment) or `subscription_cycle`.
    pub billing_reason: Option<String>,
    /// Whether it bought subscriber time; false for an account's second subscription.
    pub granted: bool,
    pub status: SubscriptionPaymentStatus,
    pub paid_at: String,
    pub refund_requested_at: Option<String>,
    pub refunded_at: Option<String>,
}

/// Who gets a gift: their Twitch or Kick login.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "RecipientInput"))]
pub struct Recipient {
    pub platform: Platform,
    pub login: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CodeBatch {
    pub id: String,
    pub name: String,
    /// Codes look like `PREFIX-XXXX-XXXX-XXXX-XXXX`.
    pub prefix: String,
    /// The item whose cosmetics a code gives, if any.
    pub item_id: Option<String>,
    pub item_name: Option<String>,
    /// Cosmetics a code gives besides the item's.
    pub badge_ids: Vec<String>,
    pub paint_ids: Vec<String>,
    /// Events whose event set a code gives (ADR 0044).
    #[serde(default)]
    pub event_ids: Vec<String>,
    pub code_count: u32,
    pub uses_per_code: u32,
    /// Uses so far, over every code.
    pub redemptions: u64,
    pub expires_at: Option<String>,
    pub disabled_at: Option<String>,
    pub created_by: Option<AccountSummary>,
    pub created_at: String,
    /// One code staff typed (`code` in the input), not generated ones (ADR 0047).
    #[serde(default)]
    pub custom: bool,
    /// The custom code itself; null for generated codes, which are never shown again.
    #[serde(default)]
    pub custom_code: Option<String>,
    /// Random characters in each generated code (16 for batches made before ADR 0047).
    #[serde(default)]
    pub code_length: u32,
    /// Most uses over every code of the batch; null: only `usesPerCode` limits.
    #[serde(default)]
    pub max_uses: Option<u32>,
    /// Most codes of this batch one account may redeem; null: any number, once each.
    #[serde(default)]
    pub per_account_limit: Option<u32>,
    /// Codes work from (RFC 3339); null: from when it was made.
    #[serde(default)]
    pub starts_at: Option<String>,
    /// A note for staff; never shown to people redeeming.
    #[serde(default)]
    pub note: String,
    /// Days of subscription a code gives, added after any running subscription.
    #[serde(default)]
    pub subscription_days: Option<u32>,
    /// The codes give their subscription days at once (ADR 0055). False for every other code
    /// with days: redeeming one opens the payment provider's free-trial checkout first, and the subscription
    /// renews at the regular price when the days end unless it was cancelled.
    #[serde(default)]
    pub skip_checkout: bool,
    /// Whether the subscription a trial code starts renews after the trial (ADR 0056). True for
    /// batches made before this could be chosen.
    #[serde(default = "yes")]
    pub auto_renew: bool,
    /// Uses held by open checkouts, not counted as used (up to 2 hours; Polar's as long as its
    /// checkout).
    #[serde(default)]
    pub pending: u64,
    /// Codes of the batch turned off one by one.
    #[serde(default)]
    pub disabled_codes: u64,
    #[serde(default)]
    pub status: CodeBatchStatus,
}

/// Where a batch stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum CodeBatchStatus {
    /// Its start is still to come.
    Scheduled,
    #[default]
    Active,
    Disabled,
    Expired,
    /// Every use is taken.
    UsedUp,
}

/// One code of a batch, as staff see it: never the code itself, unless staff typed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RedeemCodeEntry {
    pub id: String,
    /// A custom code in full; a hint of the last characters of a generated one (ADR 0059).
    pub hint: String,
    pub uses: u32,
    /// Uses held by open checkouts.
    pub pending: u32,
    pub disabled_at: Option<String>,
    pub created_at: String,
    /// The code is kept sealed with the server key, so `revealRedeemCodes` can show it to staff
    /// with `codes.reveal` (ADR 0059). False for codes made before, without a key, and custom
    /// codes (whose `hint` is the code).
    #[serde(default)]
    pub revealable: bool,
}

/// A generated code shown again to staff with `codes.reveal` (ADR 0059).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RevealedCode {
    /// The code's ID, as in `redeemCodes`.
    pub id: String,
    pub hint: String,
    /// The code as it was made; null when it was never kept (made before ADR 0059 or without a
    /// key) or can't be opened with the server's key.
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RevealedCodePage {
    pub items: Vec<RevealedCode>,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RedeemCodeEntryPage {
    pub items: Vec<RedeemCodeEntry>,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum CodeRedemptionStatus {
    /// Redeemed; the rewards were given.
    Done,
    /// In a checkout that is open now; the rewards come when the provider confirms it.
    Pending,
}

/// Who used a code of a batch, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CodeRedemption {
    pub code_id: String,
    pub code_hint: String,
    /// None once the account is gone.
    pub account: Option<AccountSummary>,
    pub status: CodeRedemptionStatus,
    pub redeemed_at: String,
    /// When the rewards were given.
    pub completed_at: Option<String>,
    /// Until when an open checkout holds its use.
    pub held_until: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CodeRedemptionPage {
    pub items: Vec<CodeRedemption>,
    pub total: u64,
}

/// An answer stored before `renews` existed (a repeated request gets it again).
fn renews() -> bool {
    true
}

/// Open this checkout to redeem the code. Rewards are granted when the provider confirms checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CodeCheckout {
    pub transaction_id: String,
    pub checkout_url: Option<String>,
    /// `sandbox` or `production`.
    pub environment: String,
    /// The use is held for you until then (RFC 3339); redeem again before then for the same
    /// checkout.
    pub held_until: String,
    /// Whether the subscription goes on at the monthly price after the free days. False: it ends
    /// by itself then, and nothing is ever charged.
    #[serde(default = "renews")]
    pub renews: bool,
    /// The checkout provider. For a Polar trial, open `checkoutUrl` in an overlay or page;
    /// for a Stripe one, go to it.
    #[serde(default = "polar")]
    pub provider: String,
    /// The plan it renews on: monthly, or the plan of the subscription you have (ADR 0112).
    #[serde(default)]
    pub plan: SubscriptionPlan,
    /// When the free time ends if you finish the checkout now: the time you still have, then the
    /// code's days (RFC 3339, ADR 0112). Null when you have no time left, so it is only the days.
    #[serde(default)]
    pub free_until: Option<String>,
    /// Whether it takes over the subscription you have (ADR 0112): that one ends when the checkout
    /// is finished, and nothing changes before.
    #[serde(default)]
    pub replaces: bool,
}

fn polar() -> String {
    "polar".to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CodeBatchPage {
    pub items: Vec<CodeBatch>,
    pub total: u64,
}

/// A new batch and its codes in plain text. Without `revealable` this is the only time they are
/// shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CreatedCodeBatch {
    pub batch: CodeBatch,
    pub codes: Vec<String>,
    /// The generated codes are also kept sealed with the server key, so staff with `codes.reveal`
    /// can see them again (ADR 0059). False without a key, and for a custom code.
    #[serde(default)]
    pub revealable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "CodeBatchInput"))]
pub struct CodeBatchInput {
    /// For staff, 1 to 64 characters.
    pub name: String,
    /// Letters or digits (upper-cased) a generated code starts with, counted in its `length` and
    /// leaving at least 6 random characters (ADR 0059): up to 6. Empty: none. Ignored with `code`.
    pub prefix: String,
    /// 1 to 1000 codes; 1 with `code`.
    pub count: u32,
    /// 1 to 1000000, default 1. Each account can use a code once.
    pub uses_per_code: Option<u32>,
    /// RFC 3339, in the future and after `startsAt`.
    pub expires_at: Option<String>,
    /// One code of your own instead of generated ones (ADR 0047, ADR 0059): 6 to 12 letters and
    /// digits, one string. Case, spaces and dashes don't matter when it is redeemed, and O reads as
    /// 0, I and L as 1. `code_taken` when it exists.
    #[serde(default)]
    pub code: Option<String>,
    /// Characters in each generated code, prefix included: 6 to 12, default 10 (ADR 0059). One
    /// string without dashes, random characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no 0, 1,
    /// I, L or O).
    #[serde(default)]
    pub length: Option<u32>,
    /// Most uses over every code of the batch, 1 to 1000000; none: no such limit.
    #[serde(default)]
    pub max_uses: Option<u32>,
    /// Most codes of this batch one account may redeem, 1 to 1000; none: any number.
    #[serde(default)]
    pub per_account_limit: Option<u32>,
    /// RFC 3339: codes work from then. None: now.
    #[serde(default)]
    pub starts_at: Option<String>,
    /// Up to 500 characters, for staff.
    #[serde(default)]
    pub note: Option<String>,
    /// Days of subscription a code gives, 1 to 3650 (added after a running subscription).
    #[serde(default)]
    pub subscription_days: Option<u32>,
    /// The codes give their subscription days at once, without the payment provider's
    /// free-trial checkout (ADR 0055). Needs `subscriptions.grant` as well, and `subscriptionDays`. Default false.
    #[serde(default)]
    pub skip_checkout: Option<bool>,
    /// For codes that start a free trial: whether the subscription renews after it (ADR 0056).
    /// Default true. False needs `subscriptionDays` and no `skipCheckout` (`bad_auto_renew`).
    #[serde(default)]
    pub auto_renew: Option<bool>,
    /// A shop item whose cosmetics a code gives. The subscription days the item has now come with
    /// them, at once and without a checkout; making such a batch needs `subscriptions.grant` too.
    pub item_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub badge_ids: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub paint_ids: Vec<String>,
    /// Events whose event set a code gives as well (ADR 0044), with the event's badges and paints.
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub event_ids: Vec<String>,
}

/// What a redeemed code gave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RedeemResult {
    /// The batch's name.
    pub name: String,
    /// Newly owned.
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
    /// Events whose event set is newly held (ADR 0044).
    #[serde(default)]
    pub events: Vec<crate::events::EventSummary>,
    /// Days of subscription the code gives (ADR 0047): given now, or when the checkout is done.
    #[serde(default)]
    pub subscription_days: Option<u32>,
    /// When your subscription now runs out (RFC 3339), once given.
    #[serde(default)]
    pub subscription_ends_at: Option<String>,
    /// Set for a checkout-gated code: nothing was given yet. Open this checkout; the rewards
    /// come when the provider confirms it.
    #[serde(default)]
    pub checkout: Option<CodeCheckout>,
}

/// Serde default for flags that are on unless sent.
fn yes() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_round_trip() {
        for s in OrderStatus::ALL {
            assert_eq!(OrderStatus::parse(s.as_str()), Some(s));
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        assert_eq!(OrderStatus::parse("PAID"), None);
    }
}
