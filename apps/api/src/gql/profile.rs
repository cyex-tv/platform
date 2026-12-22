//! GraphQL: profile.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{AccountSummary, Platform};

use super::{api_error, caller_opt, state};
use crate::{catalog, cosmetics};

#[derive(Default)]
pub struct ProfileQuery;

#[Object]
impl ProfileQuery {
    /// An account's public profile: linked Twitch and Kick logins (no IDs), roles marked public,
    /// and each channel's active set ("Active emotes"). Listed sets: `accountSets`. Null when the
    /// account is unknown, deleted or blocked.
    #[graphql(
        complexity = "10 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_profile(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Option<cyex_tv_shared::model::AccountProfile>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        catalog::account_profile(state(ctx), &account_id)
            .await
            .map_err(api_error)
    }

    /// The account behind a Twitch, Kick or Discord user ID, as `accountProfile` shows it (the
    /// same rules: null when no account has this connection, or the account is deleted or
    /// blocked). Only the Discord user ID shows in `identities`, as there. REST gives more in
    /// one call: `GET /v1/users/{platform}/{id}`.
    #[graphql(
        complexity = "10 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account_by_connection(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        platform_id: String,
    ) -> Result<Option<cyex_tv_shared::model::AccountProfile>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        let Some(account) = catalog::account_by_connection(state(ctx), platform, &platform_id)
            .await
            .map_err(api_error)?
        else {
            return Ok(None);
        };
        catalog::account_profile(state(ctx), &cyex_tv_db::ids::to_text(account))
            .await
            .map_err(api_error)
    }

    /// The badge and paint up to 100 accounts show, with the badges and paints themselves, by
    /// cyex.tv account ID (for names on profiles, tiles and lists), and the colour of their most
    /// senior public role (`nameColor`). Only accounts showing a badge or paint are listed, and
    /// with `withNameColor: true` also those with only a name colour; blocked and deleted ones
    /// never. `too_many` over 100.
    #[graphql(complexity = "10 + child_complexity")]
    async fn account_cosmetics(
        &self,
        ctx: &Context<'_>,
        account_ids: Vec<String>,
        #[graphql(default = false)] with_name_color: bool,
    ) -> Result<Vec<cyex_tv_shared::model::AccountCosmetics>> {
        cosmetics::account_cosmetics(state(ctx), &account_ids, with_name_color)
            .await
            .map_err(api_error)
    }

    /// An account's public summary. Null when the account is unknown, deleted or blocked.
    #[graphql(
        complexity = "10 + child_complexity",
        deprecation = "Use user / userByConnection / me { user }"
    )]
    async fn account(&self, ctx: &Context<'_>, id: String) -> Result<Option<AccountSummary>> {
        crate::meta::note(crate::meta::PER_ACCOUNT_QUERIES);
        catalog::account(state(ctx), &id).await.map_err(api_error)
    }

    /// An account's sub age: whether it is subscribed to cyex.tv now, since when without a gap
    /// (`since`, `streakDays`), the days subscribed in total (`totalDays`, gifted time
    /// included), and who gifted the time running now (`gift`; never an anonymous gifter). Days
    /// are whole 24-hour days, UTC; refunded time never counts. Null when the account is
    /// unknown, deleted or blocked (the account itself and staff with `billing.view`,
    /// `subscriptions.manage` or `shop.orders` still see it).
    #[graphql(complexity = "10 + child_complexity")]
    async fn subscription_age(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Option<cyex_tv_shared::model::SubscriptionAge>> {
        crate::subscription_age::subscription_age(state(ctx), caller_opt(ctx), &account_id)
            .await
            .map_err(api_error)
    }
}
