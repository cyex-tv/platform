//! GraphQL: set themes (ADR 0063, phase 2). For everyone who may change the set's emotes.

use async_graphql::{Context, Object, Result};

use super::{api_error, caller, heavy_read, state};
use crate::catalog::themes::{self, SetThemeSlot, SetThemes};

#[derive(Default)]
pub struct SetThemeQuery;

#[Object]
impl SetThemeQuery {
    /// A channel set's themes and the one it shows now. A theme shows other emotes in some of the
    /// set's slots, under the same names. For everyone who may change the set's emotes.
    async fn set_themes(&self, ctx: &Context<'_>, set_id: String) -> Result<SetThemes> {
        themes::read(state(ctx), caller(ctx)?, &set_id)
            .await
            .map_err(api_error)
    }

    /// The emotes of the set a theme changes or has approved seasonal versions for, by name.
    #[graphql(complexity = "20 + child_complexity")]
    async fn set_theme_slots(
        &self,
        ctx: &Context<'_>,
        theme_id: String,
    ) -> Result<Vec<SetThemeSlot>> {
        heavy_read(ctx)?;
        themes::slots(state(ctx), caller(ctx)?, &theme_id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SetThemeMutation;

#[Object]
impl SetThemeMutation {
    /// Add a theme to a channel set: for a `season` (its key; the approved seasonal versions of
    /// the set's emotes are picked right away), or one with a `name` of your own. At most 20 per
    /// set (`too_many_themes`), one per season and name (`theme_exists`). It isn't shown yet.
    async fn create_set_theme(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        season: Option<String>,
        name: Option<String>,
    ) -> Result<SetThemes> {
        themes::create(
            state(ctx),
            caller(ctx)?,
            &set_id,
            season.as_deref(),
            name.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Change a theme's name, or have a season's theme turn itself on and off with the season's
    /// dates (`automatic`), read in `timeZone` (an IANA name).
    async fn update_set_theme(
        &self,
        ctx: &Context<'_>,
        id: String,
        name: Option<String>,
        automatic: Option<bool>,
        time_zone: Option<String>,
    ) -> Result<SetThemes> {
        themes::update(
            state(ctx),
            caller(ctx)?,
            &id,
            name.as_deref(),
            automatic,
            time_zone.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// Delete a theme. A theme that is on is turned off first; the set keeps its normal emotes.
    async fn delete_set_theme(&self, ctx: &Context<'_>, id: String) -> Result<SetThemes> {
        themes::delete(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Show a theme, or without `themeId` the set's normal emotes. It stays until the next switch,
    /// or with `untilSeasonEnds` until its season, which must run now (`season_not_running`), is
    /// over. While a theme is on, adding an approved version of its season also adds the original,
    /// which the set shows again afterwards.
    async fn switch_set_theme(
        &self,
        ctx: &Context<'_>,
        set_id: String,
        theme_id: Option<String>,
        #[graphql(default = false)] until_season_ends: bool,
    ) -> Result<SetThemes> {
        themes::switch_theme(
            state(ctx),
            caller(ctx)?,
            &set_id,
            theme_id.as_deref(),
            until_season_ends,
        )
        .await
        .map_err(api_error)
    }

    /// Pick the emote a theme shows in the set's slot `name`: any emote you could add to the set.
    /// Without `emoteId` the theme shows the normal one there.
    async fn pick_set_theme_version(
        &self,
        ctx: &Context<'_>,
        theme_id: String,
        name: String,
        emote_id: Option<String>,
    ) -> Result<SetThemes> {
        themes::pick(
            state(ctx),
            caller(ctx)?,
            &theme_id,
            &name,
            emote_id.as_deref(),
        )
        .await
        .map_err(api_error)
    }
}
