//! GraphQL: campaigns (ADR 0056).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{Campaign, CampaignInput, CampaignOffer, SubscriptionCheckout};

use super::{api_error, caller, state};
use crate::campaigns;

#[derive(Default)]
pub struct CampaignQuery;

#[Object]
impl CampaignQuery {
    /// Every campaign, newest first, with how many accounts did its trigger, started a checkout
    /// and claimed it. Needs `campaigns.manage`.
    async fn campaigns(&self, ctx: &Context<'_>) -> Result<Vec<Campaign>> {
        let caller = caller(ctx)?;
        campaigns::list(state(ctx), caller).await.map_err(api_error)
    }

    /// The running campaigns you did the trigger of (for now: you imported emotes), with where
    /// you stand: free to claim, a checkout started and not finished, claimed, or not eligible
    /// (with the reason).
    #[graphql(complexity = "10 + child_complexity")]
    async fn my_campaign_offers(&self, ctx: &Context<'_>) -> Result<Vec<CampaignOffer>> {
        let caller = caller(ctx)?;
        campaigns::offers(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct CampaignMutation;

#[Object]
impl CampaignMutation {
    /// Makes a campaign (off until `enabled`). Needs `campaigns.manage`.
    async fn create_campaign(&self, ctx: &Context<'_>, input: CampaignInput) -> Result<Campaign> {
        let caller = caller(ctx)?;
        campaigns::create(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Changes a campaign; claims already made keep what they got. Needs `campaigns.manage`.
    async fn update_campaign(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: CampaignInput,
    ) -> Result<Campaign> {
        let caller = caller(ctx)?;
        campaigns::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Removes a campaign nobody started claiming (`campaign_in_use`: turn it off instead).
    /// Needs `campaigns.manage`.
    async fn delete_campaign(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        campaigns::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Claims a campaign's free trial: open `checkoutUrl` in Polar's overlay (payment details
    /// are taken, nothing is charged). A checkout you started and didn't finish is handed out
    /// again while it can be paid, else a new one is made. The trial starts when Polar's webhook
    /// says so; poll `myCampaignOffers` until the state is `CLAIMED`.
    async fn claim_campaign_offer(
        &self,
        ctx: &Context<'_>,
        campaign_id: String,
    ) -> Result<SubscriptionCheckout> {
        let caller = caller(ctx)?;
        campaigns::claim(state(ctx), caller, &campaign_id)
            .await
            .map_err(api_error)
    }

    /// Hides a campaign's pop-up for you. The offer stays on your subscription page.
    async fn dismiss_campaign_offer(&self, ctx: &Context<'_>, campaign_id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        campaigns::dismiss(state(ctx), caller, &campaign_id)
            .await
            .map_err(api_error)
    }
}
