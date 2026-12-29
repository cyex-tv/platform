//! GraphQL: campaigns (ADR 0056) and their trigger rules (ADR 0060).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::campaign_rules::{CampaignRule, CampaignRuleCatalog, CampaignRuleCheck};
use cyex_tv_shared::model::{Campaign, CampaignClaim, CampaignInput, CampaignOffer};

use super::{api_error, caller, state};
use crate::{campaign_rules, campaigns};

#[derive(Default)]
pub struct CampaignQuery;

#[Object]
impl CampaignQuery {
    /// Every campaign, newest first, with how many accounts did its trigger, started a checkout
    /// and claimed it. Needs `campaigns.manage` or `campaigns.view`.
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

    /// Every campaign trigger rule, oldest first, with how many accounts it fired for and when
    /// it last did (ADR 0060). Needs `campaigns.manage` or `campaigns.view`.
    async fn campaign_rules(&self, ctx: &Context<'_>) -> Result<Vec<CampaignRule>> {
        let caller = caller(ctx)?;
        campaign_rules::list(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// What trigger rules can be written against: each event, its payload fields with their
    /// types and operators, and a template. Needs `campaigns.manage` or `campaigns.view`.
    async fn campaign_rule_catalog(&self, ctx: &Context<'_>) -> Result<CampaignRuleCatalog> {
        let caller = caller(ctx)?;
        campaign_rules::catalog(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// Checks a trigger rule without saving it: every problem with its path, or the rule
    /// normalised with notes (what it replaces, a campaign that doesn't exist yet). Needs
    /// `campaigns.manage` or `campaigns.edit`.
    async fn validate_campaign_rule(
        &self,
        ctx: &Context<'_>,
        json: String,
    ) -> Result<CampaignRuleCheck> {
        let caller = caller(ctx)?;
        campaign_rules::validate(state(ctx), caller, &json)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct CampaignMutation;

#[Object]
impl CampaignMutation {
    /// Makes a campaign (off until `enabled`). Needs `campaigns.manage` or `campaigns.edit`, and
    /// `subscriptions.grant` too when it gives subscription days (`SUBSCRIPTION_DAYS`, or the
    /// trigger `PROVIDER_MOVE`).
    async fn create_campaign(&self, ctx: &Context<'_>, input: CampaignInput) -> Result<Campaign> {
        let caller = caller(ctx)?;
        campaigns::create(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Changes a campaign; claims already made keep what they got. Needs `campaigns.manage` or
    /// `campaigns.edit`, and `subscriptions.grant` too when it is on afterwards and gives
    /// subscription days (`SUBSCRIPTION_DAYS`, or the trigger `PROVIDER_MOVE`).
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
    /// Needs `campaigns.manage` or `campaigns.delete`.
    async fn delete_campaign(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        campaigns::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Takes a campaign's offer. Days (`SUBSCRIPTION_DAYS`) are added to your subscription at
    /// once, with no checkout and no card (ADR 0081); they are usually given without a claim, as
    /// soon as the campaign opens for you (an import), so this is for imports made before it
    /// started. A trial with a card (`SUBSCRIPTION_TRIAL`) answers `checkout`: open its
    /// `checkoutUrl`, Polar's in an overlay or as a page, Stripe's as a page (payment details are
    /// taken, nothing is charged); a checkout you started and didn't finish is handed out again
    /// while it can be paid. `trial_too_long` when its days and the time you still have are longer
    /// than the payment provider's longest trial. That trial starts when the provider's webhook
    /// says so; poll `myCampaignOffers` until the state is `CLAIMED`. A trial is claimed on the
    /// website (`website_only` with a token).
    async fn claim_campaign_offer(
        &self,
        ctx: &Context<'_>,
        campaign_id: String,
    ) -> Result<CampaignClaim> {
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

    /// Imports a trigger rule from its JSON: makes it, or replaces the rule with its `id` (its
    /// fires stay). `bad_rule` lists every problem as `path: reason`; `rule_in_use` when a rule
    /// that has fired would change its event or what it gives. Needs `campaigns.manage` or `campaigns.edit`.
    async fn import_campaign_rule(&self, ctx: &Context<'_>, json: String) -> Result<CampaignRule> {
        let caller = caller(ctx)?;
        campaign_rules::import(state(ctx), caller, &json)
            .await
            .map_err(api_error)
    }

    /// Switches a trigger rule on or off. Needs `campaigns.manage` or `campaigns.edit`.
    async fn set_campaign_rule_enabled(
        &self,
        ctx: &Context<'_>,
        id: String,
        enabled: bool,
    ) -> Result<CampaignRule> {
        let caller = caller(ctx)?;
        campaign_rules::set_enabled(state(ctx), caller, &id, enabled)
            .await
            .map_err(api_error)
    }

    /// Deletes a trigger rule that never fired; one that has is refused with `rule_in_use`
    /// (switch it off instead). False when it didn't exist. Needs `campaigns.manage` or `campaigns.delete`.
    async fn delete_campaign_rule(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        campaign_rules::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }
}
