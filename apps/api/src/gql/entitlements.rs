//! GraphQL: entitlements.

use async_graphql::{Context, Object, Result};

use super::{api_error, caller, state};
use crate::staff;

#[derive(Default)]
pub struct EntitlementQuery;

#[Object]
impl EntitlementQuery {
    /// An account's subscriptions: past, current and to come. There are no subscriptions yet,
    /// so this is empty until there are. Needs `billing.view`, `subscriptions.manage` or
    /// `shop.orders`.
    async fn account_subscriptions(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<cyex_tv_shared::model::AccountSubscription>> {
        let caller = caller(ctx)?;
        staff::account_subscriptions(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Where an account's renewing subscription (bought through a payment provider) stands: read-only, for
    /// staff. Needs `billing.view`, `subscriptions.manage` or `shop.orders`.
    async fn account_subscription_billing(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<cyex_tv_shared::model::SubscriptionBilling> {
        let caller = caller(ctx)?;
        staff::account_billing(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// An account's payments of the renewing subscription, newest first (the last 50),
    /// with where each refund stands. Needs `billing.view`, `subscriptions.manage` or
    /// `shop.orders`; refunding one is `refundSubscriptionPayment`.
    async fn account_subscription_payments(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<cyex_tv_shared::model::SubscriptionPayment>> {
        let caller = caller(ctx)?;
        staff::account_subscription_payments(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Gifted subscriptions an account bought or got (the last 100), any status, with the
    /// buyer whether the gift is anonymous or not. Needs `billing.view`, `subscriptions.manage`
    /// or `shop.orders`; refunding one is `refundSubscriptionGift`.
    async fn account_subscription_gifts(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<cyex_tv_shared::model::StaffGift>> {
        let caller = caller(ctx)?;
        crate::subscription_gifts::account_gifts(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// An account's "all cosmetics" flag (see `setAllCosmetics`). Needs `cosmetics.grant_all`,
    /// `cosmetics.grant` or `entitlements.view`.
    async fn account_all_cosmetics(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<cyex_tv_shared::model::AllCosmetics> {
        let caller = caller(ctx)?;
        crate::cosmetics::all_cosmetics(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// The entitlement graph of an account: every badge, paint and role it holds or held, where
    /// each came from (staff, an order, a redeem code, an event, the User role, the owner list),
    /// who gave it and when, and when and by whom it was taken away. Held ones first. Needs
    /// `entitlements.view` or `cosmetics.grant`.
    async fn entitlement_graph(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<cyex_tv_shared::model::EntitlementGrant>> {
        let caller = caller(ctx)?;
        staff::graph(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// The reverse: who holds or held one badge, paint or role, and how each got it (the latest
    /// 200 of each kind of record). Not for the User and top roles (`implicit_role`). Needs
    /// `entitlements.view` or `cosmetics.grant`.
    async fn entitlement_holders(
        &self,
        ctx: &Context<'_>,
        kind: cyex_tv_shared::model::GrantKind,
        id: String,
    ) -> Result<Vec<cyex_tv_shared::model::EntitlementGrant>> {
        let caller = caller(ctx)?;
        staff::holders(state(ctx), caller, kind, &id)
            .await
            .map_err(api_error)
    }
}
