//! GraphQL: subscriber rewards (ADR 0050).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    CosmeticKind, SubscriberProgress, SubscriberReward, SubscriberRewardBoard,
    SubscriberRewardInput, SubscriberRewardItemRef, SubscriberRewardPreview, SubscriberRewardRun,
};

use super::{api_error, caller, state};
use crate::subscriber_rewards;

#[derive(Default)]
pub struct SubscriberRewardQuery;

#[Object]
impl SubscriberRewardQuery {
    /// The Subscribers admin page: every reward (one per month step, every subscriber first)
    /// with its badges and paints and how many accounts have it or wait for it, the running
    /// subscribers, the next run (00:00 or 12:00 Europe/Berlin), a run going now and the last
    /// ten. Needs `cosmetics.subscriber_rewards` or `cosmetics.subscriber_run`.
    async fn subscriber_rewards(&self, ctx: &Context<'_>) -> Result<SubscriberRewardBoard> {
        let caller = caller(ctx)?;
        subscriber_rewards::board(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// What a reward of `minMonths` with these cosmetics would give now: accounts that qualify
    /// and miss one, and how many cosmetics. Needs `cosmetics.subscriber_rewards`.
    async fn subscriber_reward_preview(
        &self,
        ctx: &Context<'_>,
        min_months: u32,
        items: Vec<SubscriberRewardItemRef>,
    ) -> Result<SubscriberRewardPreview> {
        let caller = caller(ctx)?;
        subscriber_rewards::preview(state(ctx), caller, min_months, &items)
            .await
            .map_err(api_error)
    }

    /// Your subscribed time in months (30 days each, in total) and the launched reward steps.
    async fn my_subscriber_progress(&self, ctx: &Context<'_>) -> Result<SubscriberProgress> {
        let caller = caller(ctx)?;
        subscriber_rewards::progress(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SubscriberRewardMutation;

#[Object]
impl SubscriberRewardMutation {
    /// Makes a reward from existing badges and paints. Needs `cosmetics.subscriber_rewards`.
    async fn create_subscriber_reward(
        &self,
        ctx: &Context<'_>,
        input: SubscriberRewardInput,
    ) -> Result<SubscriberReward> {
        let caller = caller(ctx)?;
        subscriber_rewards::create(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Changes a reward. Nothing it gave is taken back. Needs `cosmetics.subscriber_rewards`.
    async fn update_subscriber_reward(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: SubscriberRewardInput,
    ) -> Result<SubscriberReward> {
        let caller = caller(ctx)?;
        subscriber_rewards::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Ends a reward now: it gives nothing more and is listed as ended. Whoever got its
    /// cosmetics keeps them. Needs `cosmetics.subscriber_rewards`.
    async fn end_subscriber_reward(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<SubscriberReward> {
        let caller = caller(ctx)?;
        subscriber_rewards::end_now(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Hides one badge or paint of a reward from "This month's cosmetics" on the subscription
    /// hub, or shows it again. The reward still gives it. Needs `cosmetics.subscriber_rewards`.
    async fn set_subscriber_reward_item_hidden(
        &self,
        ctx: &Context<'_>,
        reward_id: String,
        kind: CosmeticKind,
        cosmetic_id: String,
        hidden: bool,
    ) -> Result<SubscriberReward> {
        let caller = caller(ctx)?;
        subscriber_rewards::set_item_hidden(
            state(ctx),
            caller,
            &reward_id,
            kind,
            &cosmetic_id,
            hidden,
        )
        .await
        .map_err(api_error)
    }

    /// Removes a reward; whoever got its cosmetics keeps them. Needs
    /// `cosmetics.subscriber_rewards`.
    async fn delete_subscriber_reward(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        subscriber_rewards::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Gives one reward now to everyone who qualifies, launching it if it isn't live. Needs
    /// `cosmetics.subscriber_run` (and `cosmetics.subscriber_rewards` to launch).
    async fn push_subscriber_reward(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<SubscriberRewardRun> {
        let caller = caller(ctx)?;
        subscriber_rewards::push(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Runs everything pending now, like the 00:00 and 12:00 runs. Needs
    /// `cosmetics.subscriber_run`.
    async fn run_subscriber_rewards(&self, ctx: &Context<'_>) -> Result<SubscriberRewardRun> {
        let caller = caller(ctx)?;
        subscriber_rewards::run_now(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}
