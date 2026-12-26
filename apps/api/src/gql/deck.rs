//! GraphQL: cyex deck cosmetics on cyex.tv (ADR 0064; the calls go to cyex-api in `deck`), and
//! cyex deck's public badges (ADR 0101, `deck_badges`).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{DeckBadgeCatalog, Platform, UserDeckBadges};

use super::{api_error, caller, state};
use crate::deck::{self, DeckCosmetics};
use crate::deck_badges;

#[derive(Default)]
pub struct DeckQuery;

#[Object]
impl DeckQuery {
    /// Every cyex deck badge (ADR 0101). Public, the same for everyone. Clients cache it
    /// (`GET /v1/deck/badges` has an ETag). `unavailable` until it was read from cyex deck once.
    async fn deck_badges(&self, ctx: &Context<'_>) -> Result<DeckBadgeCatalog> {
        deck_badges::catalog(state(ctx)).map_err(api_error)
    }

    /// The cyex deck badges up to 100 chatters show, in the order asked. Only chatters showing
    /// one are listed. Deck badges belong to Twitch users, so `KICK` lists nobody. For everyone
    /// who shows one, read `GET /v1/deck/badges/users`.
    async fn user_deck_badges(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        user_ids: Vec<String>,
    ) -> Result<Vec<UserDeckBadges>> {
        deck_badges::users(state(ctx), platform, &user_ids).map_err(api_error)
    }

    /// The cyex deck badges of one of your linked Twitch accounts (primary or secondary), the
    /// pick and cyex Plus as status. Without `twitchId`, only whether the link to cyex deck is
    /// set up (`available`). A Twitch ID not linked to your account is `forbidden`; cyex deck
    /// down or slow is `unavailable`.
    async fn my_deck_cosmetics(
        &self,
        ctx: &Context<'_>,
        twitch_id: Option<String>,
    ) -> Result<DeckCosmetics> {
        let caller = caller(ctx)?;
        deck::my_deck(state(ctx), caller, twitch_id.as_deref())
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct DeckMutation;

#[Object]
impl DeckMutation {
    /// Picks the one-time cyex deck badge one of your linked Twitch accounts shows in chat; null
    /// shows none. Answers the cosmetics already changed. A pick cyex deck refuses is
    /// `deck_refused` with cyex deck's own message.
    async fn pick_deck_badge(
        &self,
        ctx: &Context<'_>,
        twitch_id: String,
        badge: Option<String>,
    ) -> Result<DeckCosmetics> {
        let caller = caller(ctx)?;
        deck::pick_deck(state(ctx), caller, &twitch_id, badge.as_deref())
            .await
            .map_err(api_error)
    }
}
