//! GraphQL: cosmetics.

use async_graphql::{Context, MaybeUndefined, Object, Result};
use cyex_tv_shared::model::{
    Badge, BadgeSiteName, CosmeticCatalog, CosmeticCollection, CosmeticCount, CosmeticCounts,
    CosmeticImage, CosmeticKind, CreateBadge, Entitlement, EntitlementPage, GrantCosmetic,
    OwnedCosmetics, Paint, PaintInput, Platform, UpdateBadge, UserCosmetics,
};

use super::{api_error, caller, state};
use crate::cosmetics;

#[derive(Default)]
pub struct CosmeticQuery;

#[Object]
impl CosmeticQuery {
    /// Every cyex.tv chat badge and name paint (ADR 0015, 0089), also those nobody holds and that
    /// aren't for sale. Public, the same for everyone. Clients cache it (`GET /v1/cosmetics` has
    /// an ETag) and follow the `cosmetics` topic.
    async fn cosmetics(&self, ctx: &Context<'_>) -> Result<CosmeticCatalog> {
        cosmetics::catalog(state(ctx)).await.map_err(api_error)
    }

    /// For the cyex.tv website only: what it calls some badges on its own pages (ADR 0109). These are
    /// NOT the badges' names. Don't show them in a third-party app: use `name` and `tooltip` of
    /// `cosmetics` there. Only badges with such a label are listed.
    async fn badge_site_names(&self, ctx: &Context<'_>) -> Result<Vec<BadgeSiteName>> {
        cosmetics::badge_site_names(state(ctx))
            .await
            .map_err(api_error)
    }

    /// How many accounts own each badge and paint, and how many show it in chat now.
    /// Every cosmetic is listed, zeros included. Public; a tally, up to a minute old.
    #[graphql(complexity = "100 + child_complexity")]
    async fn cosmetic_counts(&self, ctx: &Context<'_>) -> Result<CosmeticCounts> {
        cosmetics::counts(state(ctx)).await.map_err(api_error)
    }

    /// How many accounts own one badge or paint (`owners`), and how many show it in chat now
    /// (`active`), by its catalog ID. Null for an unknown ID. Public.
    #[graphql(complexity = "5 + child_complexity")]
    async fn cosmetic_count(&self, ctx: &Context<'_>, id: String) -> Result<Option<CosmeticCount>> {
        cosmetics::count(state(ctx), &id).await.map_err(api_error)
    }

    /// The badge and paint up to 100 chatters show, as catalog IDs. Only chatters showing
    /// something are listed.
    async fn user_cosmetics(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        user_ids: Vec<String>,
    ) -> Result<Vec<UserCosmetics>> {
        cosmetics::user_cosmetics(state(ctx), platform, &user_ids)
            .await
            .map_err(api_error)
    }

    /// Every badge and paint an account owns, for its profile. Public: what it collected, not
    /// how or since when. An unknown, deleted or blocked account owns none.
    async fn cosmetic_collection(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<CosmeticCollection> {
        cosmetics::collection(state(ctx), &account_id)
            .await
            .map_err(api_error)
    }

    /// The cosmetics you own and show; with `accountId`, those of an account you edit with
    /// `PROFILE`, or any account for staff with `cosmetics.grant`. A registered app gets your own
    /// only (`forbidden`).
    async fn my_cosmetics(
        &self,
        ctx: &Context<'_>,
        account_id: Option<String>,
    ) -> Result<OwnedCosmetics> {
        let caller = caller(ctx)?;
        cosmetics::my_cosmetics(state(ctx), caller, account_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Your paint generator history in the admin paint studio, as the JSON text the studio saved
    /// (`[]` when there is none yet). Needs `cosmetics.manage` or `cosmetics.paints`.
    async fn paint_studio_history(&self, ctx: &Context<'_>) -> Result<String> {
        let caller = caller(ctx)?;
        cosmetics::studio_history(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// A badge or paint picture, to see whether its files are made (`ready`). Needs
    /// `cosmetics.manage`, or `cosmetics.badges` or `cosmetics.paints` for that kind.
    async fn cosmetic_image(&self, ctx: &Context<'_>, id: String) -> Result<Option<CosmeticImage>> {
        let caller = caller(ctx)?;
        cosmetics::image(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Who owns which badges or paints, newest first; narrow it with `accountId` and/or
    /// `cosmeticId`. `perPage` is 1 to 100, default 50. Needs `cosmetics.grant`.
    #[allow(clippy::too_many_arguments)]
    async fn cosmetic_entitlements(
        &self,
        ctx: &Context<'_>,
        kind: CosmeticKind,
        account_id: Option<String>,
        cosmetic_id: Option<String>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<EntitlementPage> {
        let caller = caller(ctx)?;
        cosmetics::entitlements(
            state(ctx),
            caller,
            kind,
            account_id.as_deref(),
            cosmetic_id.as_deref(),
            page,
            per_page,
        )
        .await
        .map_err(api_error)
    }
}

#[derive(Default)]
pub struct CosmeticMutation;

#[Object]
impl CosmeticMutation {
    /// Pick the badge and paint you show, from what you own (ADR 0015). Leave a field out to keep
    /// it; send null or an empty string to show none. A subscriber-only one needs a subscription
    /// (`subscription_required`, ADR 0047). With `ownerId`, for an account you edit
    /// with `PROFILE`, or any account for staff with `cosmetics.grant`. `fontId` is the font the
    /// username shows in, one of the catalog's `fonts`: for subscribers, like a subscriber-only one
    /// (ADR 0094).
    async fn select_cosmetics(
        &self,
        ctx: &Context<'_>,
        badge_id: MaybeUndefined<String>,
        paint_id: MaybeUndefined<String>,
        font_id: MaybeUndefined<String>,
        owner_id: Option<String>,
    ) -> Result<OwnedCosmetics> {
        let caller = caller(ctx)?;
        let pick = |m: MaybeUndefined<String>| match m {
            MaybeUndefined::Undefined => cosmetics::Pick::Keep,
            MaybeUndefined::Null => cosmetics::Pick::Clear,
            MaybeUndefined::Value(v) => cosmetics::Pick::Set(v),
        };
        cosmetics::select(
            state(ctx),
            caller,
            owner_id.as_deref(),
            &pick(badge_id),
            &pick(paint_id),
            &pick(font_id),
        )
        .await
        .map_err(api_error)
    }

    /// Replace your paint generator history in the admin paint studio: a JSON array of up to
    /// 200 objects in 256 KB (`bad_studio_history`). Needs `cosmetics.manage` or `cosmetics.paints`.
    async fn save_paint_studio_history(&self, ctx: &Context<'_>, history: String) -> Result<bool> {
        let caller = caller(ctx)?;
        cosmetics::save_studio_history(state(ctx), caller, &history)
            .await
            .map_err(api_error)
    }

    /// Make a badge from a ready badge picture (`POST /v1/cosmetics/images`). Needs
    /// `cosmetics.manage` or `cosmetics.badges`. Audited; publishes `cosmetic.created`.
    async fn create_badge(&self, ctx: &Context<'_>, input: CreateBadge) -> Result<Badge> {
        let caller = caller(ctx)?;
        cosmetics::create_badge(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Change a badge's name, tooltip or picture. Needs `cosmetics.manage` or `cosmetics.badges`. Audited.
    async fn update_badge(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: UpdateBadge,
    ) -> Result<Badge> {
        let caller = caller(ctx)?;
        cosmetics::update_badge(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Set what the cyex.tv website calls a badge on its own pages (`badgeSiteNames`), 1 to 32
    /// characters. Left out or empty: the badge's own name again (answers null). The badge itself,
    /// as chat clients read it, doesn't change. Needs `cosmetics.manage` or `cosmetics.badges`. Audited.
    async fn set_badge_site_name(
        &self,
        ctx: &Context<'_>,
        badge_id: String,
        site_name: Option<String>,
    ) -> Result<Option<BadgeSiteName>> {
        let caller = caller(ctx)?;
        cosmetics::set_badge_site_name(state(ctx), caller, &badge_id, site_name.as_deref())
            .await
            .map_err(api_error)
    }

    /// Delete a badge: everyone loses it and stops showing it. False when there was none. Needs
    /// `cosmetics.manage` or `cosmetics.delete`. Audited.
    async fn delete_badge(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        cosmetics::delete_badge(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Make a badge or paint picture's files again from its stored original: a badge made
    /// before the 128, 256 and 512 px sizes gets them. Its files stay in use until the new set
    /// is made; read `cosmeticImage(id)` to see it. `original_missing` when the original is
    /// gone (upload it again). Needs `cosmetics.manage`, or `cosmetics.badges` or `cosmetics.paints` for that kind. Audited.
    async fn remake_cosmetic_image(&self, ctx: &Context<'_>, id: String) -> Result<CosmeticImage> {
        let caller = caller(ctx)?;
        cosmetics::remake_image(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Make a paint. Needs `cosmetics.manage` or `cosmetics.paints`. Audited; publishes `cosmetic.created`.
    async fn create_paint(&self, ctx: &Context<'_>, input: PaintInput) -> Result<Paint> {
        let caller = caller(ctx)?;
        cosmetics::create_paint(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Replace every field of a paint. Needs `cosmetics.manage` or `cosmetics.paints`. Audited.
    async fn update_paint(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: PaintInput,
    ) -> Result<Paint> {
        let caller = caller(ctx)?;
        cosmetics::update_paint(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Delete a paint: everyone loses it and stops showing it. False when there was none. Needs
    /// `cosmetics.manage` or `cosmetics.delete`. Audited.
    async fn delete_paint(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        cosmetics::delete_paint(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Give an account a badge or paint, with an optional reason. Not your own (`own_account`),
    /// unless you are the owner. Needs `cosmetics.grant`. Audited.
    async fn grant_cosmetic(&self, ctx: &Context<'_>, input: GrantCosmetic) -> Result<Entitlement> {
        let caller = caller(ctx)?;
        cosmetics::grant(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Turn an account's "all cosmetics" on or off. While on, the account is entitled to every
    /// badge and paint, including ones made later (a computed source, no rows copied). Turning
    /// it off takes back only that: anything it holds through a grant, purchase, code or event
    /// stays, and a badge or paint it showed but no longer owns is unequipped. Not on for your own
    /// (`own_account`), unless you are the owner. Needs `cosmetics.grant_all`. Audited.
    async fn set_all_cosmetics(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        enabled: bool,
    ) -> Result<cyex_tv_shared::model::AllCosmetics> {
        let caller = caller(ctx)?;
        cosmetics::set_all_cosmetics(state(ctx), caller, &account_id, enabled)
            .await
            .map_err(api_error)
    }

    /// Make a badge or paint subscriber-only, or not (ADR 0047). Owners keep it either way; an
    /// account that isn't a subscriber can't pick it (`subscription_required`) and shows none in
    /// its place. False when it already was so. Needs `cosmetics.manage`, or `cosmetics.badges` or `cosmetics.paints` for that kind. Audited.
    async fn set_cosmetic_requires_subscription(
        &self,
        ctx: &Context<'_>,
        kind: CosmeticKind,
        id: String,
        required: bool,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        cosmetics::set_requires_subscription(state(ctx), caller, kind, &id, required)
            .await
            .map_err(api_error)
    }

    /// Take a badge or paint away; if they showed it, it stops. False when they didn't own it.
    /// When they also have it another way (bought, by code, an event or a gift goal), it stays
    /// theirs through that: revoke it again to take that away too. Needs `cosmetics.grant`.
    /// Audited.
    async fn revoke_cosmetic(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        kind: CosmeticKind,
        cosmetic_id: String,
        reason: Option<String>,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        cosmetics::revoke(
            state(ctx),
            caller,
            &account_id,
            kind,
            &cosmetic_id,
            reason.as_deref(),
        )
        .await
        .map_err(api_error)
    }
}
