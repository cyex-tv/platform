//! GraphQL: event gift goals (ADR 0053).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{EventGiftGoal, EventGiftGoalInput, EventGiftProgress};

use super::{api_error, caller, state};
use crate::event_gift_goals;

#[derive(Default)]
pub struct EventGiftGoalQuery;

#[Object]
impl EventGiftGoalQuery {
    /// An event's gift goals, by gifts needed, with how many accounts reached each. Needs
    /// `events.manage`. The public side is `event(slug).giftGoals`.
    #[graphql(complexity = "10 + child_complexity")]
    async fn event_gift_goals(
        &self,
        ctx: &Context<'_>,
        event_id: String,
    ) -> Result<Vec<EventGiftGoal>> {
        let caller = caller(ctx)?;
        event_gift_goals::goals(state(ctx), caller, &event_id)
            .await
            .map_err(api_error)
    }

    /// Your own gifting progress toward an event's goals: months gifted inside each goal's
    /// window, and which goals you reached. Nobody else's.
    async fn my_event_gift_progress(
        &self,
        ctx: &Context<'_>,
        event_id: String,
    ) -> Result<EventGiftProgress> {
        let caller = caller(ctx)?;
        event_gift_goals::progress(state(ctx), caller, &event_id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct EventGiftGoalMutation;

#[Object]
impl EventGiftGoalMutation {
    /// Makes a gift goal for an event and gives its cosmetics to everyone who already reached
    /// it. Needs `events.manage`. `bad_goal`, `goal_taken`, `cosmetic_in_goal`, `bad_time`.
    async fn create_event_gift_goal(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        input: EventGiftGoalInput,
    ) -> Result<EventGiftGoal> {
        let caller = caller(ctx)?;
        event_gift_goals::create(state(ctx), caller, &event_id, &input)
            .await
            .map_err(api_error)
    }

    /// Changes a gift goal and recounts the accounts it concerns: a goal made harder takes
    /// back what only it gave. Needs `events.manage`.
    async fn update_event_gift_goal(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: EventGiftGoalInput,
    ) -> Result<EventGiftGoal> {
        let caller = caller(ctx)?;
        event_gift_goals::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Removes a gift goal; whoever got its cosmetics keeps them. Needs `events.manage`.
    async fn delete_event_gift_goal(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        event_gift_goals::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }
}
