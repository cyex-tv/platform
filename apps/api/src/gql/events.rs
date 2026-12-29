//! GraphQL: events and their event sets (ADR 0044), and switchable global sets (ADR 0045).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::events::{
    CreateEvent, EarnedEventSet, EmoteEvent, EventGrantOutcome, EventHolderPage, EventListGrant,
    EventRevokeOutcome, EventState, GlobalSets, UpdateEvent,
};

use super::sets::{Held, SetAnswer, filled, filled_one};
use super::{api_error, caller, caller_opt, heavy_read, state};
use crate::{event_sets, global_sets};

#[derive(Default)]
pub struct EventQuery;

#[Object]
impl EventQuery {
    /// An event by its slug (or ID): live and ended ones for everyone, drafts for staff with
    /// `events.manage` or `events.grant`. `held` says whether you hold its set.
    #[graphql(complexity = "10 + child_complexity")]
    async fn event(&self, ctx: &Context<'_>, slug: String) -> Result<Option<Held<EmoteEvent>>> {
        let event = event_sets::event(state(ctx), caller_opt(ctx), &slug)
            .await
            .map_err(api_error)?;
        match event {
            Some(event) => filled_one(ctx, event, |e| &mut e.set).await.map(Some),
            None => Ok(None),
        }
    }

    /// Events, newest first, of one state or all (at most 200). Staff with `events.manage` or
    /// `events.grant`.
    async fn events(
        &self,
        ctx: &Context<'_>,
        #[graphql(name = "state")] filter: Option<EventState>,
    ) -> Result<Held<Vec<EmoteEvent>>> {
        let caller = caller(ctx)?;
        let events = event_sets::events(state(ctx), caller, filter)
            .await
            .map_err(api_error)?;
        filled(ctx, events, |e| &mut e.set).await
    }

    /// The event sets an account earned, newest first. They show in its chat after its personal
    /// set, wherever the channel allows personal emotes.
    #[graphql(
        complexity = "10 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_event_sets(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Held<Vec<EarnedEventSet>>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        heavy_read(ctx)?;
        let earned = event_sets::account_event_sets(state(ctx), caller_opt(ctx), &account_id)
            .await
            .map_err(api_error)?;
        filled(ctx, earned, |e| &mut e.set).await
    }

    /// Who holds an event's set, newest first, narrowed by a login or name. `perPage` is 1 to
    /// 100. Staff with `events.manage` or `events.grant`.
    async fn event_holders(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        search: Option<String>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<EventHolderPage> {
        let caller = caller(ctx)?;
        event_sets::holders(
            state(ctx),
            caller,
            &event_id,
            search.as_deref(),
            page,
            per_page,
        )
        .await
        .map_err(api_error)
    }

    /// Every global set, which one is active, and a scheduled switch (ADR 0045). Staff with
    /// `global_set.edit` or `global_set.switch`.
    async fn global_sets(&self, ctx: &Context<'_>) -> Result<GlobalSets> {
        let caller = caller(ctx)?;
        global_sets::global_sets(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct EventMutation;

#[Object]
impl EventMutation {
    /// Make a draft event with an empty event set (`events.manage`). Fill the set with
    /// `addSetEmote`: only emotes approved for personal use go in. `bad_slug`, `slug_taken`,
    /// `bad_name`, `bad_time`, `bad_capacity`, `bad_cosmetics`, `bad_role`, `bad_image`.
    async fn create_event(
        &self,
        ctx: &Context<'_>,
        input: CreateEvent,
    ) -> Result<Held<EmoteEvent>> {
        let caller = caller(ctx)?;
        let event = event_sets::create_event(state(ctx), caller, &input)
            .await
            .map_err(api_error)?;
        filled_one(ctx, event, |e| &mut e.set).await
    }

    /// Change, publish (`state: LIVE`) or end (`state: ENDED`) an event (`events.manage`).
    /// Ending keeps every holder's set. Audited.
    async fn update_event(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: UpdateEvent,
    ) -> Result<Held<EmoteEvent>> {
        let caller = caller(ctx)?;
        let event = event_sets::update_event(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)?;
        filled_one(ctx, event, |e| &mut e.set).await
    }

    /// Delete an event nobody holds, with its set (`events.manage`). `event_has_holders`
    /// otherwise: end it instead.
    async fn delete_event(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        event_sets::delete_event(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Give one account the event's set and its badges and paints (`events.grant`). False when
    /// it held the set already. Only the owner gives it to themselves (`own_account`). Audited; the
    /// account is told.
    async fn grant_event_set(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        account_id: String,
        reason: Option<String>,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        event_sets::grant_one(
            state(ctx),
            caller,
            &event_id,
            &account_id,
            reason.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Give the event's set to up to 1.000 Twitch or Kick logins or IDs at once
    /// (`events.grant`). Says who got it, who had it and who has no account; your own account is
    /// left out (`refused`) unless you are the owner. Safe to repeat.
    async fn grant_event_set_list(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        input: EventListGrant,
    ) -> Result<EventGrantOutcome> {
        let caller = caller(ctx)?;
        event_sets::grant_list(state(ctx), caller, &event_id, &input)
            .await
            .map_err(api_error)
    }

    /// Take the event's set back from an account (`events.revoke`). False when it didn't hold
    /// it. Until staff grant it again it can't claim it or get it by code. The event's badges and paints stay (revoke them like any cosmetic). Audited.
    async fn revoke_event_set(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        account_id: String,
        reason: Option<String>,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        event_sets::revoke(
            state(ctx),
            caller,
            &event_id,
            &account_id,
            reason.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Take back everything the event gave an account: its set (`events.revoke`) and each badge
    /// and paint it holds because of the event (also `cosmetics.grant`). Cosmetics held through
    /// another source stay. One transaction; each part audited and the account told. Single
    /// cosmetics are taken back with `revokeCosmetic`.
    async fn revoke_event_everything(
        &self,
        ctx: &Context<'_>,
        event_id: String,
        account_id: String,
        reason: Option<String>,
    ) -> Result<EventRevokeOutcome> {
        let caller = caller(ctx)?;
        event_sets::revoke_everything(
            state(ctx),
            caller,
            &event_id,
            &account_id,
            reason.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Claim the event's set while its claim window is open. `claim_closed`,
    /// `claim_role_required`, `already_held`; `forbidden` when staff took it back from you.
    async fn claim_event(&self, ctx: &Context<'_>, event_id: String) -> Result<Held<EmoteEvent>> {
        let caller = caller(ctx)?;
        let event = event_sets::claim(state(ctx), caller, &event_id)
            .await
            .map_err(api_error)?;
        filled_one(ctx, event, |e| &mut e.set).await
    }

    /// Make a new global set (`global_set.edit`), empty or a copy of another global set. It
    /// isn't active until `setActiveGlobalSet` or a schedule makes it so.
    async fn create_global_set(
        &self,
        ctx: &Context<'_>,
        name: String,
        copy_from: Option<String>,
    ) -> Result<SetAnswer> {
        let caller = caller(ctx)?;
        let set = global_sets::create(state(ctx), caller, &name, copy_from.as_deref())
            .await
            .map_err(api_error)?;
        SetAnswer::one(ctx, set).await
    }

    /// Make a global set the active one now (`global_set.switch`): every client reading the
    /// global set gets it. With keepSchedule, preserve future switches or start the scheduled set early with its original end. Switching away ends a running window. Audited.
    async fn set_active_global_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        keep_schedule: Option<bool>,
    ) -> Result<GlobalSets> {
        let caller = caller(ctx)?;
        global_sets::set_active(state(ctx), caller, &id, keep_schedule.unwrap_or(false))
            .await
            .map_err(api_error)
    }

    /// Switch to a global set at `startsAt` (RFC 3339, in the future) and, with `endsAt`, back
    /// to the set active now (`global_set.switch`). Replaces a pending schedule. Audited.
    async fn schedule_global_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        starts_at: String,
        ends_at: Option<String>,
    ) -> Result<GlobalSets> {
        let caller = caller(ctx)?;
        global_sets::schedule(state(ctx), caller, &id, &starts_at, ends_at.as_deref())
            .await
            .map_err(api_error)
    }

    /// Drop a pending global set switch (`global_set.switch`).
    async fn cancel_global_set_schedule(&self, ctx: &Context<'_>) -> Result<GlobalSets> {
        let caller = caller(ctx)?;
        global_sets::cancel_schedule(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}
