//! GraphQL: sets.

use std::borrow::Cow;

use async_graphql::parser::types::Field;
use async_graphql::registry::Registry;
use async_graphql::{
    Context, ContextBase, ContextSelectionSet, ID, Object, OutputType, Positioned, Result,
    ServerResult, Value,
};
use cyex_tv_auth::Caller;
use cyex_tv_shared::model::{
    AddSetEmote, ClonedSet, CreateSet, EmoteSet, SetChanges, SetEmote, SetEmotePage, SetSummary,
    SetVisibility, UpdateSet, UpdateSetEmote,
};

use super::{api_error, caller, caller_opt, client_ip, heavy_read, state};
use crate::catalog::{self, AnswerSets, Places, Reader};
use crate::limits::ClientIp;
use crate::state::AppState;
use crate::views::OpenSet;

/// Reads whole sets for this request. `public_ids::PublicIds` gives each its [`AnswerSets`].
fn reader<'a, T>(ctx: &ContextBase<'a, T>) -> Reader<'a> {
    let caller = ctx.data_opt::<Option<Caller>>().and_then(Option::as_ref);
    let ip = ctx.data_opt::<ClientIp>().map_or("", |ip| ip.0.as_str());
    Reader::Gql {
        answers: &ctx.data_unchecked::<AppState>().limits.whole_set_answers,
        answer: ctx.data_unchecked::<AnswerSets>(),
        person: crate::limits::person_key(caller, ip),
    }
}

/// An `EmoteSet` whose emotes are read only when the query selects them, right before they are
/// written into the answer: a request's sets are loaded one after the other.
pub(super) struct SetAnswer {
    set: OpenSet,
    emotes: bool,
}

impl SetAnswer {
    /// `set` for the field `ctx` resolves.
    pub(super) async fn one(ctx: &Context<'_>, set: OpenSet) -> Result<Self> {
        let mut answers = Self::all(ctx, vec![set]).await?;
        Ok(answers.swap_remove(0))
    }

    /// `sets` for the list field `ctx` resolves.
    pub(super) async fn all(ctx: &Context<'_>, sets: Vec<OpenSet>) -> Result<Vec<Self>> {
        let emotes = ctx.look_ahead().field("emotes").exists();
        if emotes {
            count(ctx, &sets)?;
        }
        Ok(sets.into_iter().map(|set| Self { set, emotes }).collect())
    }
}

impl OutputType for SetAnswer {
    fn type_name() -> Cow<'static, str> {
        <EmoteSet as OutputType>::type_name()
    }

    fn create_type_info(registry: &mut Registry) -> String {
        <EmoteSet as OutputType>::create_type_info(registry)
    }

    async fn resolve(
        &self,
        ctx: &ContextSelectionSet<'_>,
        field: &Positioned<Field>,
    ) -> ServerResult<Value> {
        if !self.emotes {
            return OutputType::resolve(self.set.facts(), ctx, field).await;
        }
        let state = ctx.data_unchecked::<AppState>();
        let (set, _places) = catalog::whole_set(state, &reader(ctx), self.set.clone())
            .await
            .map_err(|err| api_error(err).into_server_error(field.pos))?;
        OutputType::resolve(&set, ctx, field).await
    }
}

/// Counts whole sets to what the answer may have of them.
fn count(ctx: &Context<'_>, sets: &[OpenSet]) -> Result<()> {
    ctx.data_unchecked::<AnswerSets>()
        .count(sets)
        .map_err(api_error)
}

/// A value with sets inside it, and the places those take until it is written into the answer.
pub(super) struct Held<T> {
    value: T,
    _places: Places,
}

impl<T> Held<T> {
    pub(super) fn new(value: T, places: Places) -> Self {
        Self {
            value,
            _places: places,
        }
    }
}

impl<T: OutputType> OutputType for Held<T> {
    fn type_name() -> Cow<'static, str> {
        T::type_name()
    }

    fn qualified_type_name() -> String {
        T::qualified_type_name()
    }

    fn introspection_type_name(&self) -> Cow<'static, str> {
        self.value.introspection_type_name()
    }

    fn create_type_info(registry: &mut Registry) -> String {
        T::create_type_info(registry)
    }

    async fn resolve(
        &self,
        ctx: &ContextSelectionSet<'_>,
        field: &Positioned<Field>,
    ) -> ServerResult<Value> {
        self.value.resolve(ctx, field).await
    }
}

/// Sets for a field whose answer has them inside another type, each with whether the query selects
/// its emotes: those that it does are read together, so their places are taken once.
pub(super) async fn answered(
    ctx: &Context<'_>,
    sets: Vec<(OpenSet, bool)>,
) -> Result<(Vec<EmoteSet>, Places)> {
    let whole: Vec<OpenSet> = sets
        .iter()
        .filter(|(_, emotes)| *emotes)
        .map(|(set, _)| set.clone())
        .collect();
    count(ctx, &whole)?;
    let (whole, places) = catalog::whole_sets(state(ctx), &reader(ctx), whole)
        .await
        .map_err(api_error)?;
    let mut whole = whole.into_iter();
    let sets = sets
        .into_iter()
        .filter_map(|(set, emotes)| {
            if emotes {
                whole.next()
            } else {
                Some(set.into_facts())
            }
        })
        .collect();
    Ok((sets, places))
}

/// Values that each have a set in their field `set`, with the emotes of those sets when the query
/// selects them there.
pub(super) async fn filled<T>(
    ctx: &Context<'_>,
    unread: Vec<(T, OpenSet)>,
    set_of: fn(&mut T) -> &mut EmoteSet,
) -> Result<Held<Vec<T>>> {
    let emotes = ctx.look_ahead().field("set").field("emotes").exists();
    let (mut values, sets): (Vec<T>, Vec<OpenSet>) = unread.into_iter().unzip();
    let sets = sets.into_iter().map(|set| (set, emotes)).collect();
    let (sets, places) = answered(ctx, sets).await?;
    for (value, set) in values.iter_mut().zip(sets) {
        *set_of(value) = set;
    }
    Ok(Held::new(values, places))
}

/// [`filled`] for one.
pub(super) async fn filled_one<T>(
    ctx: &Context<'_>,
    unread: (T, OpenSet),
    set_of: fn(&mut T) -> &mut EmoteSet,
) -> Result<Held<T>> {
    let Held {
        mut value,
        _places: places,
    } = filled(ctx, vec![unread], set_of).await?;
    Ok(Held::new(value.swap_remove(0), places))
}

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
    /// its owner, an editor or staff (a channel's active set is always public). With `emotesUpTo`,
    /// a set that uses more slots than that comes with `emotes` empty: `slotsUsed` says so, and
    /// `setEmotes` reads them in pages. Without it a very big set may not fit into one answer
    /// (`too_many_fields`), and one of more than 10.000 emotes is refused (`too_many`).
    #[graphql(complexity = "10 + child_complexity")]
    async fn set(
        &self,
        ctx: &Context<'_>,
        id: String,
        emotes_up_to: Option<u32>,
    ) -> Result<Option<SetAnswer>> {
        let set = catalog::open_set(state(ctx), caller_opt(ctx), &id)
            .await
            .map_err(api_error)?;
        match set {
            Some(set) if emotes_up_to.is_some_and(|most| set.facts().slots_used > most) => {
                Ok(Some(SetAnswer { set, emotes: false }))
            }
            Some(set) => SetAnswer::one(ctx, set).await.map(Some),
            None => Ok(None),
        }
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
    ) -> Result<Held<catalog::NameClashReport>> {
        let caller = caller(ctx)?;
        let (report, places) = catalog::set_name_clashes(state(ctx), &reader(ctx), caller, &set_id)
            .await
            .map_err(api_error)?;
        Ok(Held::new(report, places))
    }

    /// Several sets at once, in the order asked, each once (ADR 0035): who may see what is the
    /// rule of `set`, and unknown or hidden sets are left out. At most 25 IDs (`too_many`); one
    /// call costs what that many `set` lookups would, in complexity and in the public reads
    /// limit (one read per ID, as `POST /v1/sets/lookup`; `rate_limited` past it). The sets an
    /// answer has with their `emotes` come to 8.000 emotes at most (`too_many`), in this field and
    /// every other: for more, leave `emotes` out and read them in pages (`setEmotes`).
    #[graphql(complexity = "ids.len() * (10 + child_complexity)")]
    async fn sets(&self, ctx: &Context<'_>, ids: Vec<ID>) -> Result<Vec<SetAnswer>> {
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
        let sets = catalog::sets_by_ids(state(ctx), caller_opt(ctx), &ids)
            .await
            .map_err(api_error)?;
        SetAnswer::all(ctx, sets).await
    }

    /// What changed in a set after `since`, a `version` you hold (delta sync, ADR 0035). Apply
    /// `added`, `renamed` and `updated` as upserts by emote ID and `removedIds` as deletes, then
    /// keep `version`. `full: true` (with the whole set in `set`) when the change log no longer
    /// reaches back to `since` (7 days or 1.000 versions), `since` isn't a version of this set, or
    /// an emote in it went private before it was approved. Null when `set` would be.
    #[graphql(complexity = "50 + child_complexity")]
    async fn set_changes(
        &self,
        ctx: &Context<'_>,
        id: String,
        since: i64,
    ) -> Result<Option<Held<SetChanges>>> {
        let (state, caller) = (state(ctx), caller_opt(ctx));
        let asked = ctx.look_ahead().field("set");
        let (whole, emotes) = (asked.exists(), asked.field("emotes").exists());
        let changes = catalog::set_changes(state, &reader(ctx), caller, &id, since)
            .await
            .map_err(api_error)?;
        let Some((mut changes, places)) = changes else {
            return Ok(None);
        };
        if !(changes.full && whole) {
            return Ok(Some(Held::new(changes, places)));
        }
        drop(places);
        let set = catalog::open_set(state, caller, &id)
            .await
            .map_err(api_error)?;
        let Some(set) = set else {
            return Ok(None);
        };
        // Read after `changes`: it may be newer already.
        changes.version = set.facts().version;
        changes.name = set.facts().name.clone();
        let (mut sets, places) = answered(ctx, vec![(set, emotes)]).await?;
        changes.set = sets.pop();
        Ok(Some(Held::new(changes, places)))
    }

    /// What you may set a set's capacity to (`updateSet`): from the emotes it holds (at least 1)
    /// to the owner's `set_capacity_max` role limit or the slots everyone has (ADR 0103), or 1.000.000 with
    /// `sets.edit_any`. Null when you can't change its capacity: always for the owner of a personal
    /// set, whose slots come from their roles (3, or 10 for a subscriber; ADR 0038). Signed in.
    #[graphql(complexity = "10 + child_complexity")]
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
    #[graphql(complexity = "10 + child_complexity")]
    async fn global_set(&self, ctx: &Context<'_>) -> Result<SetAnswer> {
        let set = catalog::global_set(state(ctx), caller_opt(ctx))
            .await
            .map_err(api_error)?;
        SetAnswer::one(ctx, set).await
    }
}

#[derive(Default)]
pub struct SetMutation;

#[Object]
impl SetMutation {
    /// Restore membership and aliases only if the preview is still current (`slot_changed`).
    /// Emotes that are gone or not allowed any more stay out: the preview's `unavailable`. Counts
    /// as 10 set edits (`rate_limited`).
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

    /// Create a channel set. Every account has its personal set from sign-up, so `PERSONAL` answers
    /// `personal_set_exists`. Staff with `sets.personal` make further ones with it (`isExtra`), for
    /// themselves or with `ownerId` for an account below their role: at most 10 per account
    /// (`limit_reached`). With `ownerId`, for an account you edit with `SETS`. At most 100 channel sets per account (`limit_reached`); one
    /// that has more keeps them. Counts as a set edit: 300 a minute per account (`rate_limited`).
    async fn create_set(&self, ctx: &Context<'_>, input: CreateSet) -> Result<SetAnswer> {
        let caller = caller(ctx)?;
        let set = catalog::create_set(state(ctx), caller, &input)
            .await
            .map_err(api_error)?;
        SetAnswer::one(ctx, set).await
    }

    /// Copy a set you can open into a new channel set: yours, or with `ownerId` one for an account
    /// you edit with `SETS`. Name defaults to the source's; the copy is public (`UNLISTED` and `PRIVATE` need `sets.edit_any`). Emotes go in
    /// as `addSetEmote` would put them, in order, keeping their names: up to the capacity,
    /// approved and pending ones, never other people's private emotes. A set staff took off the
    /// listings can't be copied (`forbidden`), and an account with 100 channel sets gets no more
    /// (`limit_reached`).
    /// 30 copies an hour. `rate_limited`, `not_found`, `forbidden`, `bad_name`.
    async fn clone_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        name: Option<String>,
        owner_id: Option<String>,
        visibility: Option<SetVisibility>,
    ) -> Result<Held<ClonedSet>> {
        let caller = caller(ctx)?;
        let made = catalog::clone_set(
            state(ctx),
            caller,
            &id,
            name.as_deref(),
            owner_id.as_deref(),
            visibility,
        )
        .await
        .map_err(api_error)?;
        let emotes = ctx.look_ahead().field("set").field("emotes").exists();
        let (mut sets, places) = answered(ctx, vec![(made.set, emotes)]).await?;
        let cloned = ClonedSet {
            set: sets.swap_remove(0),
            copied: made.copied,
            skipped: made.skipped,
        };
        Ok(Held::new(cloned, places))
    }

    /// Rename a set or change its capacity (owner, editors, account editors with `SETS`). Capacity
    /// is 1 to the owner's `set_capacity_max` role limit or the slots they have (`capacity_over_limit`
    /// above it), up to 1.000.000 with `sets.edit_any` or `sets.capacity` (on other people's sets, unless you are
    /// the owner), and never below the emotes the set holds
    /// (`capacity_too_low`); see `setCapacityRange`. Every set is public: `visibility` other than
    /// what it is needs `sets.edit_any` (`bad_visibility`), and a set staff hide leaves the channels
    /// that show it. Staff change the sets of accounts below their highest role only
    /// (`not_below_you`). A personal set's slots can't be changed by
    /// its owner (`forbidden`): staff with `sets.edit_any` set an override, or `resetCapacity` it
    /// away; both are audited as `set.capacity_changed`. Counts as a set edit (`rate_limited`).
    async fn update_set(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: UpdateSet,
    ) -> Result<SetAnswer> {
        let caller = caller(ctx)?;
        let set = catalog::update_set(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)?;
        SetAnswer::one(ctx, set).await
    }

    /// Delete a set. Its owner, or their account editors with `SETS`. A channel's active set
    /// can't be deleted. Counts as a set edit (`rate_limited`).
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
    /// `member_ambiguous` when it is in the set more than once. The name it has already changes
    /// nothing.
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
    /// `EMOTES`. On cyex.tv only (`website_only` with a token), at most 50 per set
    /// (`too_many_editors`).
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
