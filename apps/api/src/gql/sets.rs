//! GraphQL: sets.

use async_graphql::{Context, ID, Object, Result};
use cyex_tv_shared::model::{
    AddSetEmote, ClonedSet, CreateSet, EmoteSet, SetChanges, SetEmote, SetEmotePage, SetSummary,
    SetVisibility, UpdateSet, UpdateSetEmote,
};

use super::{api_error, caller, caller_opt, client_ip, heavy_read, state};
use crate::catalog;

#[derive(Default)]
pub struct SetQuery;

#[Object]
impl SetQuery {
    /// The last 100 edits. Set owners also get seven midnight previews.
    #[graphql(complexity = "30 + child_complexity")]
    async fn set_history(
        &self,
        ctx: &Context<'_>,
        set_id: String,
    ) -> Result<catalog::history::SetHistory> {
        catalog::history::read(state(ctx), caller(ctx)?, &set_id)
            .await
            .map_err(api_error)
    }

    /// A set with its emotes. Null when there is none, or when it is `PRIVATE` and you are not
    /// its owner, an editor or staff (a channel's active set is always public).
    #[graphql(complexity = "10 + child_complexity")]
    async fn set(&self, ctx: &Context<'_>, id: String) -> Result<Option<EmoteSet>> {
        catalog::set(state(ctx), caller_opt(ctx), &id)
            .await
            .map_err(api_error)
    }

    /// Which names of a set you can edit are also used by the channel showing it on 7TV, BTTV
    /// or FFZ (their channel sets and global sets), compared exactly, case included. On demand:
    /// at most 6 requests to the providers, reused for 5 minutes (global sets for an hour), and
    /// 20 checks an hour per account (`rate_limited`). Twitch's and Kick's own emotes aren't
    /// compared. `not_found` or `forbidden` when you can't edit the set.
    #[graphql(complexity = "30 + child_complexity")]
    async fn set_name_clashes(
        &self,
        ctx: &Context<'_>,
        set_id: String,
    ) -> Result<catalog::NameClashReport> {
        let caller = caller(ctx)?;
        catalog::set_name_clashes(state(ctx), caller, &set_id)
            .await
            .map_err(api_error)
    }

    /// Several sets at once, in the order asked, each once (ADR 0035): who may see what is the
    /// rule of `set`, and unknown or hidden sets are left out. At most 25 IDs (`too_many`); one
    /// call costs what that many `set` lookups would, in complexity and in the public reads
    /// limit (one read per ID, as `POST /v1/sets/lookup`; `rate_limited` past it).
    #[graphql(complexity = "ids.len() * (10 + child_complexity)")]
    async fn sets(&self, ctx: &Context<'_>, ids: Vec<ID>) -> Result<Vec<EmoteSet>> {
        if ids.len() > catalog::SETS_LOOKUP_LIMIT {
            return Err(api_error(catalog::too_many_ids(
                "sets",
                catalog::SETS_LOOKUP_LIMIT,
                ids.len(),
            )));
        }
        let key = ctx
            .data_opt::<Option<crate::developers::KeyUse>>()
            .copied()
            .flatten();
        crate::limits::take_reads(state(ctx), client_ip(ctx), key.as_ref(), ids.len(), 0).map_err(
            |(wait, _)| {
                api_error(crate::errors::rate_limited_in(
                    "Too many read requests. Try again in a minute.",
                    wait,
                ))
            },
        )?;
        let ids: Vec<String> = ids.into_iter().map(|id| id.0).collect();
        catalog::sets_by_ids(state(ctx), caller_opt(ctx), &ids)
            .await
            .map_err(api_error)
    }

    /// What changed in a set after `since`, a `version` you hold (delta sync, ADR 0035). Apply
    /// `added`, `renamed` and `updated` as upserts by emote ID and `removedIds` as deletes, then
    /// keep `version`. `full: true` (with the whole set in `set`) when the change log no longer
    /// reaches back to `since` (7 days or 1.000 versions) or `since` isn't a version of this
    /// set. Null when `set` would be.
    #[graphql(complexity = "10 + child_complexity")]
    async fn set_changes(
        &self,
        ctx: &Context<'_>,
        id: String,
        since: i64,
    ) -> Result<Option<SetChanges>> {
        catalog::set_changes(state(ctx), caller_opt(ctx), &id, since)
            .await
            .map_err(api_error)
    }

    /// What you may set a set's capacity to (`updateSet`): from the emotes it holds (at least 1)
    /// to the owner's `set_capacity_max` role limit or the slots everyone has (ADR 0103), or 1.000.000 with
    /// `sets.edit_any`. Null when you can't change its capacity: always for the owner of a personal
    /// set, whose slots come from their roles (3, or 10 for a subscriber; ADR 0038). Signed in.
    async fn set_capacity_range(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<Option<cyex_tv_shared::model::SetCapacityRange>> {
        let caller = caller(ctx)?;
        catalog::set_capacity_range(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// A page of a set's emotes, oldest first, for sets too big to read whole. Who may see what is
    /// the rule of `set`; an unknown or hidden set is an empty page. `query` keeps the emotes whose
    /// name in the set or own name contains it (case-insensitive). `perPage` is 1 to 200, default
    /// 120; `total` counts every match.
    /// Pass a page's `next` as `after` for the page after it (cursor paging, ADR 0030; `page` is
    /// ignored then, and nothing is shown twice or skipped when rows are added meanwhile).
    #[graphql(complexity = "10 + child_complexity")]
    async fn set_emotes(
        &self,
        ctx: &Context<'_>,
        id: String,
        query: Option<String>,
        page: Option<u32>,
        per_page: Option<u32>,
        after: Option<String>,
    ) -> Result<SetEmotePage> {
        catalog::set_emotes(
            state(ctx),
            caller_opt(ctx),
            &id,
            query.as_deref(),
            page,
            per_page,
            after.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// An account's `LISTED` sets as profile cards, oldest first, at most 50. `preview` is how
    /// many of each set's newest emotes to include, 0 to 50, default 12. Empty when the account
    /// is unknown, deleted or blocked. Counts as a heavy read: 120 a minute per account, or per IP
    /// signed out (`rate_limited`), and a high query cost.
    #[graphql(
        complexity = "100 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_sets(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        preview: Option<u32>,
    ) -> Result<Vec<SetSummary>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        heavy_read(ctx)?;
        catalog::account_sets(state(ctx), caller_opt(ctx), &account_id, preview)
            .await
            .map_err(api_error)
    }

    /// The cyex.tv global set, shown in every channel.
    async fn global_set(&self, ctx: &Context<'_>) -> Result<EmoteSet> {
        catalog::global_set(state(ctx), caller_opt(ctx))
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SetMutation;

#[Object]
impl SetMutation {
    /// Restore membership and aliases only if the preview is still current.
    async fn restore_set_snapshot(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        at: String,
        expected_version: String,
    ) -> Result<bool> {
        catalog::history::restore(state(ctx), caller(ctx)?, &set_id, &at, &expected_version)
            .await
            .map_err(api_error)
    }

    /// Create a channel set. Every account has its personal set from sign-up (one per account), so
    /// `PERSONAL` answers `personal_set_exists` unless it was deleted. With `ownerId`, for an
    /// account you edit with `SETS`.
    async fn create_set(&self, ctx: &Context<'_>, input: CreateSet) -> Result<EmoteSet> {
        let caller = caller(ctx)?;
        catalog::create_set(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Copy a set you can open into a new channel set: yours, or with `ownerId` one for an account
    /// you edit with `SETS`. Name defaults to the source's; the copy is public (`UNLISTED` and `PRIVATE` need `sets.edit_any`). Emotes go in
    /// as `addSetEmote` would put them, in order, keeping their names: up to the capacity,
    /// approved and pending ones, never other people's private emotes.
    /// 30 copies an hour. `rate_limited`, `not_found`, `forbidden`, `bad_name`.
    async fn clone_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        name: Option<String>,
        owner_id: Option<String>,
        visibility: Option<SetVisibility>,
    ) -> Result<ClonedSet> {
        let caller = caller(ctx)?;
        catalog::clone_set(
            state(ctx),
            caller,
            &id,
            name.as_deref(),
            owner_id.as_deref(),
            visibility,
        )
        .await
        .map_err(api_error)
    }

    /// Rename a set or change its capacity (owner, editors, account editors with `SETS`). Capacity
    /// is 1 to the owner's `set_capacity_max` role limit or the slots they have (`capacity_over_limit`
    /// above it), up to 1.000.000 with `sets.edit_any`, and never below the emotes the set holds
    /// (`capacity_too_low`); see `setCapacityRange`. Every set is public: `visibility` other than
    /// what it is needs `sets.edit_any` (`bad_visibility`). A personal set's slots can't be changed by
    /// its owner (`forbidden`): staff with `sets.edit_any` set an override, or `resetCapacity` it
    /// away; both are audited as `set.capacity_changed`.
    async fn update_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: UpdateSet,
    ) -> Result<EmoteSet> {
        let caller = caller(ctx)?;
        catalog::update_set(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Delete a set. Its owner, or their account editors with `SETS`. A channel's active set
    /// can't be deleted.
    async fn delete_set(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        catalog::delete_set(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Add an emote to a set. Personal sets take approved emotes only. `input.name` adds it under
    /// another name (an alias, ADR 0071): the same emote can be in a set several times under
    /// different names, each taking a slot. `name_taken` when the name is used by another emote,
    /// `already_in_set` when this emote has it already.
    async fn add_set_emote(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        emote_id: String,
        input: Option<AddSetEmote>,
    ) -> Result<SetEmote> {
        let caller = caller(ctx)?;
        catalog::add_set_emote(
            state(ctx),
            caller,
            &set_id,
            &emote_id,
            &input.unwrap_or_default(),
        )
        .await
        .map_err(api_error)
    }

    /// Rename an emote in a set, or change its zero-width flag there. `name` is the name of the
    /// slot to change (ADR 0071); without it the emote's only slot in the set, or
    /// `member_ambiguous` when it is in the set more than once.
    async fn update_set_emote(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        emote_id: String,
        name: Option<String>,
        input: UpdateSetEmote,
    ) -> Result<SetEmote> {
        let caller = caller(ctx)?;
        catalog::update_set_emote(
            state(ctx),
            caller,
            &set_id,
            &emote_id,
            name.as_deref(),
            &input,
        )
        .await
        .map_err(api_error)
    }

    /// Remove an emote from a set. `name` is the name of the slot to remove (ADR 0071); without it
    /// the emote's only slot in the set, or `member_ambiguous` when it is in the set more than
    /// once. False when there was no such slot.
    async fn remove_set_emote(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        emote_id: String,
        name: Option<String>,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        catalog::remove_set_emote(state(ctx), caller, &set_id, &emote_id, name.as_deref())
            .await
            .map_err(api_error)
    }

    /// Make someone an editor of a set. Its owner, or their account editors with `EDITORS` and
    /// `EMOTES`.
    async fn add_set_editor(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        account_id: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        catalog::add_set_editor(state(ctx), caller, &set_id, &account_id)
            .await
            .map_err(api_error)
    }

    /// Remove an editor. Owner, or the editor themselves.
    async fn remove_set_editor(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        account_id: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        catalog::remove_set_editor(state(ctx), caller, &set_id, &account_id)
            .await
            .map_err(api_error)
    }
}
