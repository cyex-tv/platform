//! GraphQL: activity.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{ActivityEntry, ActivityPage, Channel};

use super::{api_error, caller_opt, heavy_read, state};
use crate::{activity, catalog};

#[derive(Default)]
pub struct ActivityQuery;

#[Object]
impl ActivityQuery {
    /// An account's public activity, newest first, like 7TV's "Activity" tab: sets and emotes the
    /// owner or their editors changed, the active set, badge and paint picks, approved uploads.
    /// Page back with `before` (an entry ID); `limit` is 1 to 100, default 30. Empty when the
    /// account is unknown, deleted or blocked. Nothing private or from moderation shows. A page
    /// can be shorter than `limit` and still not the last: use `accountActivityPage` to know.
    /// Anyone but the owner and staff pages back through the newest 100 lines only.
    /// A heavy read: 120 a minute per account, or per IP signed out (`rate_limited`).
    #[graphql(
        complexity = "100 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_activity(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        before: Option<String>,
        limit: Option<u32>,
    ) -> Result<Vec<ActivityEntry>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        heavy_read(ctx)?;
        activity::account_activity(
            state(ctx),
            caller_opt(ctx),
            &account_id,
            before.as_deref(),
            limit,
        )
        .await
        .map_err(api_error)
    }

    /// `accountActivity` with a cursor: `next` is the `before` for the following page, null when
    /// there is none. A page can hold fewer than `limit` entries and still have a `next`, because
    /// the feed skips what isn't public.
    ///
    /// `filter` narrows it: `groups` (emotes, sets, cosmetics, editors; editor lines only show
    /// when asked for), `actorId` (only lines by the owner or that editor), and `since` /
    /// `until` (RFC 3339; `bad_time` otherwise).
    ///
    /// Only the owner and staff (`users.view`) see the whole feed and may narrow it by time. For
    /// everyone else it is the newest 100 lines, all time: `since` and `until` are ignored and
    /// paging ends at the 100th line (`next` is null there; a cursor past it gets no entries).
    #[graphql(
        complexity = "100 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_activity_page(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        before: Option<String>,
        limit: Option<u32>,
        filter: Option<cyex_tv_shared::model::ActivityFilter>,
    ) -> Result<ActivityPage> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        heavy_read(ctx)?;
        activity::account_activity_where(
            state(ctx),
            caller_opt(ctx),
            &account_id,
            before.as_deref(),
            limit,
            filter.as_ref(),
        )
        .await
        .map_err(api_error)
    }

    /// An emote's public activity, newest first: `EMOTE_UPLOADED` (when it was approved, shown
    /// as by its owner) and `SET_EMOTE_ADDED`, `SET_EMOTE_REMOVED`, `SET_EMOTE_RENAMED` in listed
    /// sets, by their owners and account editors. Page back with `before` (an entry ID); `limit`
    /// is 1 to 100, default 30. Empty when the emote is unknown or not public. Nothing private or
    /// from moderation shows. A page can be shorter than `limit` and still not the last: use
    /// `emoteActivityPage` to know. A heavy read: 120 a minute per account, or per IP signed out
    /// (`rate_limited`).
    #[graphql(complexity = "100 + child_complexity")]
    async fn emote_activity(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
        before: Option<String>,
        limit: Option<u32>,
    ) -> Result<Vec<ActivityEntry>> {
        heavy_read(ctx)?;
        activity::emote_activity(state(ctx), &emote_id, before.as_deref(), limit)
            .await
            .map_err(api_error)
    }

    /// `emoteActivity` with a cursor: `next` is the `before` for the following page, null when
    /// there is none. A page can hold fewer than `limit` entries and still have a `next`.
    /// `actorId` keeps only the lines shown as by that account (an upload is its owner's).
    #[graphql(complexity = "100 + child_complexity")]
    async fn emote_activity_page(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
        before: Option<String>,
        limit: Option<u32>,
        actor_id: Option<String>,
    ) -> Result<ActivityPage> {
        heavy_read(ctx)?;
        activity::emote_activity_where(
            state(ctx),
            &emote_id,
            before.as_deref(),
            limit,
            actor_id.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Who an account's (`accountId`) or an emote's (`emoteId`; exactly one, `bad_scope`
    /// otherwise) public activity shows most often as by, most lines first (the newest 2000
    /// lines are counted): the people a "By" filter offers before anything is typed. For an
    /// account, `filter`'s groups apply (its `actorId` doesn't), and its `since` and `until` for
    /// the owner and staff only, as in the feed. Empty when the feed is. `limit` 1 to 10, default
    /// 5. A heavy read, as the feed.
    #[graphql(complexity = "100 + child_complexity")]
    async fn activity_top_actors(
        &self,
        ctx: &Context<'_>,
        account_id: Option<String>,
        emote_id: Option<String>,
        filter: Option<cyex_tv_shared::model::ActivityFilter>,
        limit: Option<u32>,
    ) -> Result<Vec<cyex_tv_shared::model::PersonCount>> {
        heavy_read(ctx)?;
        crate::top_people::activity_top_actors(
            state(ctx),
            caller_opt(ctx),
            account_id.as_deref(),
            emote_id.as_deref(),
            filter.as_ref(),
            limit,
        )
        .await
        .map_err(api_error)
    }

    /// An emote's history, newest first: what happened to the emote itself (uploaded, listing
    /// and personal use approved or denied, made public, unlisted or private, renamed, retagged,
    /// transferred, deleted, restored, taken down), never set changes (`emoteChannelUses` has those).
    /// Whoever may see the emote (the rule of `emote`) may read it; reasons never show, and the
    /// `actor` is named when it is the emote's owner, or to readers with `audit.view` or
    /// `emotes.review`. Page back with `next` as `before`; `limit` is 1 to 100, default 30 (audit
    /// rows: one can make several lines). Empty for an unknown, hidden or merged emote. A heavy
    /// read, as `emoteActivity`.
    #[graphql(complexity = "100 + child_complexity")]
    async fn emote_lifecycle(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
        before: Option<String>,
        limit: Option<u32>,
    ) -> Result<cyex_tv_shared::model::EmoteLifecyclePage> {
        heavy_read(ctx)?;
        crate::lifecycle::emote_lifecycle(
            state(ctx),
            caller_opt(ctx),
            &emote_id,
            before.as_deref(),
            limit,
        )
        .await
        .map_err(api_error)
    }

    /// `emoteChannels` with each channel's set (`setId`, `setName`), the emote's name there
    /// (`alias`) and when it was added (`addedAt`), sorted like `emoteChannels`. Only listed sets
    /// show; channels of deleted or blocked accounts never do. `limit` is 1 to 50, default 8;
    /// `offset` 0 to 10000. With `perAccount`, someone using it on Twitch and Kick comes once, the
    /// other channel in `others`, and `limit` and `offset` count people. Empty when the emote is
    /// unknown or not public.
    #[graphql(complexity = "20 + child_complexity")]
    async fn emote_channel_uses(
        &self,
        ctx: &Context<'_>,
        id: String,
        limit: Option<u32>,
        offset: Option<u32>,
        #[graphql(default)] per_account: bool,
    ) -> Result<Vec<cyex_tv_shared::model::EmoteChannelUse>> {
        catalog::emote_channel_uses(state(ctx), &id, limit, offset, per_account)
            .await
            .map_err(api_error)
    }

    /// Channels whose active set holds the emote: by the most senior role their account shows
    /// publicly (a running subscription counts), then the most recently added. `limit` is 1 to 50,
    /// default 8; `offset` skips that many (0 to 10000, default 0) for paging. Only listed sets
    /// count. Empty when the emote is unknown or not public.
    #[graphql(complexity = "20 + child_complexity")]
    async fn emote_channels(
        &self,
        ctx: &Context<'_>,
        id: String,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> Result<Vec<Channel>> {
        catalog::emote_channels(state(ctx), &id, limit, offset)
            .await
            .map_err(api_error)
    }
}
