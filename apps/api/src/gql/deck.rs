//! GraphQL: cyex deck cosmetics on cyex.tv (ADR 0064). The calls go to cyex-api in `deck`.

use async_graphql::{Context, Object, Result};

use super::{api_error, caller, state};
use crate::deck::{self, DeckCosmetics};

#[derive(Default)]
pub struct DeckQuery;

#[Object]
impl DeckQuery {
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
