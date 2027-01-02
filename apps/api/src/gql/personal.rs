//! GraphQL: personal.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    ChatterEmoteSets, EmotePage, EmoteSet, FavoriteEmotes, HiddenCreator, HiddenEmote,
    PersonalSetEntry, Platform,
};

use super::sets::{Held, SetAnswer, answered};
use super::{api_error, caller, state};
use crate::{account, catalog, favorites, personal};

/// Personal sets as `PersonalSetEntry` lists them.
fn entries(users: Vec<String>, sets: Vec<EmoteSet>) -> Vec<PersonalSetEntry> {
    users
        .into_iter()
        .zip(sets)
        .map(|(platform_user_id, set)| PersonalSetEntry {
            platform_user_id,
            set,
        })
        .collect()
}

fn wanted(ctx: &Context<'_>) -> favorites::Wanted {
    let asked = ctx.look_ahead();
    favorites::Wanted {
        keys: asked.field("keys").exists(),
        account_name: asked.field("accountName").exists(),
    }
}

#[derive(Default)]
pub struct PersonalQuery;

#[Object]
impl PersonalQuery {
    /// One user's personal set.
    #[graphql(complexity = "10 + child_complexity")]
    async fn personal_set(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
    ) -> Result<Option<SetAnswer>> {
        let mut found = catalog::personal_sets(state(ctx), platform, &[id])
            .await
            .map_err(api_error)?;
        match found.pop() {
            Some((_, set)) => SetAnswer::one(ctx, set).await.map(Some),
            None => Ok(None),
        }
    }

    /// Personal sets for up to 100 chatters at once (`too_many`); every 10 chatters cost what one
    /// `personalSet` would.
    #[graphql(complexity = "5 + user_ids.len().div_ceil(10) * (10 + child_complexity)")]
    async fn personal_sets(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        user_ids: Vec<String>,
    ) -> Result<Held<Vec<PersonalSetEntry>>> {
        let emotes = ctx.look_ahead().field("set").field("emotes").exists();
        let (users, sets): (Vec<_>, Vec<_>) =
            catalog::personal_sets(state(ctx), platform, &user_ids)
                .await
                .map_err(api_error)?
                .into_iter()
                .map(|(user, set)| (user, (set, emotes)))
                .unzip();
        let (sets, places) = answered(ctx, sets).await?;
        Ok(Held::new(entries(users, sets), places))
    }

    /// Personal and event sets for up to 100 chatters at once (ADR 0044): `sets` as
    /// `personalSets` answers, in `eventHolders` each chatter's further sets (personal ones staff
    /// made, ADR 0120, then event sets, newest earned first) and in `eventSets` each of those
    /// sets once. Show the personal set first, then those in order; none of them where
    /// the channel turned personal emotes off. Costs what `personalSets` does.
    #[graphql(complexity = "5 + user_ids.len().div_ceil(10) * (10 + child_complexity)")]
    async fn chatter_emote_sets(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        user_ids: Vec<String>,
    ) -> Result<Held<ChatterEmoteSets>> {
        let asked = ctx.look_ahead();
        let personal = asked.field("sets").field("set").field("emotes").exists();
        let events = asked.field("eventSets").field("emotes").exists();
        let found = catalog::chatter_emote_sets(state(ctx), platform, &user_ids)
            .await
            .map_err(api_error)?;
        let (users, mut sets): (Vec<_>, Vec<_>) = found
            .personal
            .into_iter()
            .map(|(user, set)| (user, (set, personal)))
            .unzip();
        sets.extend(found.event_sets.into_iter().map(|set| (set, events)));
        let (mut sets, places) = answered(ctx, sets).await?;
        let event_sets = sets.split_off(users.len());
        let chatters = ChatterEmoteSets {
            sets: entries(users, sets),
            event_holders: found.holders,
            event_sets,
        };
        Ok(Held::new(chatters, places))
    }

    /// The sets you own, then the ones you edit. Pending emotes included. An app without the scope
    /// `sets.emotes` or `channels.active_set` gets your own sets only, and none that staff hid.
    /// The sets an answer has with their `emotes` come to 8.000 emotes at most (`too_many`): leave
    /// `emotes` out for a list of many sets, and read the one you open with `set` or `setEmotes`.
    #[graphql(complexity = "100 + child_complexity")]
    async fn my_sets(&self, ctx: &Context<'_>) -> Result<Vec<SetAnswer>> {
        let caller = caller(ctx)?;
        let sets = catalog::own_and_edited_sets(state(ctx), caller)
            .await
            .map_err(api_error)?;
        SetAnswer::all(ctx, sets).await
    }

    /// Your own emotes in every state, newest first. `perPage` is 1 to 100, default 50.
    /// Pass a page's `next` as `after` for the page after it (cursor paging, ADR 0030; `page` is
    /// ignored then, and nothing is shown twice or skipped when rows are added meanwhile).
    async fn my_emotes(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
        after: Option<String>,
    ) -> Result<EmotePage> {
        let caller = caller(ctx)?;
        catalog::my_emotes(state(ctx), caller, page, per_page, after.as_deref())
            .await
            .map_err(api_error)
    }

    /// Emotes you hid from your own view ("Hide for me"), the latest first: all of them, up to
    /// 1000. Only you can read it; the public reads stay the same for everyone, so filter with
    /// this list (and `hiddenCreators`) on your side.
    async fn hidden_emotes(&self, ctx: &Context<'_>) -> Result<Vec<HiddenEmote>> {
        let caller = caller(ctx)?;
        personal::hidden_emotes(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// Your favorite emotes, the same on the website and in the browser extension. Only you can
    /// read them.
    #[graphql(complexity = "50")]
    async fn my_favorite_emotes(&self, ctx: &Context<'_>) -> Result<FavoriteEmotes> {
        let caller = caller(ctx)?;
        favorites::mine(state(ctx), caller, wanted(ctx))
            .await
            .map_err(api_error)
    }

    /// Creators whose emotes you hid from your own view, the latest first: all of them, up to 200.
    /// Only you can read it.
    async fn hidden_creators(&self, ctx: &Context<'_>) -> Result<Vec<HiddenCreator>> {
        let caller = caller(ctx)?;
        personal::hidden_creators(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct PersonalMutation;

#[Object]
impl PersonalMutation {
    /// Mark your notifications read: those in `ids` (up to 100; others' IDs are ignored), or all
    /// of them without `ids`. Returns how many were unread.
    async fn mark_notifications_read(
        &self,
        ctx: &Context<'_>,
        ids: Option<Vec<String>>,
    ) -> Result<u64> {
        let caller = caller(ctx)?;
        account::mark_read(state(ctx), caller, ids.as_deref())
            .await
            .map_err(api_error)
    }

    /// Hide an emote from your own view. True when newly hidden, false when it was already.
    /// `not_found` for an emote you can't see, `limit_reached` at 1000 hidden emotes.
    async fn hide_emote(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        personal::hide_emote(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Show an emote you hid again. False when it wasn't hidden.
    async fn unhide_emote(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        personal::unhide_emote(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Add and remove favorite emotes in one step, all or nothing; answers the list afterwards. A
    /// key is `provider:id` (see `FavoriteEmotes.keys`); new ones go last. Adding one that is there
    /// or removing one that isn't changes nothing. At most 200 keys in each list
    /// (`too_many_keys`) and 1.000 favorites (`favorites_full`); `bad_favorites` for something that
    /// isn't a key, or a key in both lists.
    #[graphql(complexity = "50")]
    async fn change_favorite_emotes(
        &self,
        ctx: &Context<'_>,
        add: Option<Vec<String>>,
        remove: Option<Vec<String>>,
    ) -> Result<FavoriteEmotes> {
        let caller = caller(ctx)?;
        favorites::change(
            state(ctx),
            caller,
            &add.unwrap_or_default(),
            &remove.unwrap_or_default(),
            wanted(ctx),
        )
        .await
        .map_err(api_error)
    }

    /// Hide every emote by a creator from your own view. True when newly hidden. `not_found` for
    /// an unknown account, `own_account` for yourself, `limit_reached` at 200 creators.
    async fn hide_creator(&self, ctx: &Context<'_>, account_id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        personal::hide_creator(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Show a creator's emotes again. False when they weren't hidden.
    async fn unhide_creator(&self, ctx: &Context<'_>, account_id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        personal::unhide_creator(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }
}
