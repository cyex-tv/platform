//! GraphQL: seasonal emotes (ADR 0063). Public reads (`seasons`, `emoteSeasonal`), what a
//! signed-in account may do (`seasonalPermit`, `suggestSeasonalVersion`, `reportSeasonalLink`),
//! the Seasonal review tab (`seasonal.review`) and the season list (`seasons.manage`).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::seasonal::{
    EmoteFamily, EmoteSeasonal, FamilySuggestion, Season, SeasonInput, SeasonUpdate,
    SeasonalCounts, SeasonalLink, SeasonalLinkChange, SeasonalLinkDetail, SeasonalLinkPage,
    SeasonalPermit, SeasonalQueueSection, SuggestSeasonalInput,
};

use super::{api_error, caller, caller_opt, client_ip, state};
use crate::seasonal::{self, families, reports, review, seasons};

#[derive(Default)]
pub struct SeasonalQuery;

#[Object]
impl SeasonalQuery {
    /// The seasons seasonal versions are made for, by their default start (moving ones last).
    /// `includeRetired: true` adds retired ones, for staff with `seasons.manage` or
    /// `seasonal.review` (`forbidden` for anyone else).
    #[graphql(complexity = "5 + child_complexity")]
    async fn seasons(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = false)] include_retired: bool,
    ) -> Result<Vec<Season>> {
        seasonal::seasons(state(ctx), caller_opt(ctx), include_retired)
            .await
            .map_err(api_error)
    }

    /// The seasonal side of an emote page: the approved versions of the emote and its copies,
    /// and what the emote is an approved version of. Only links that are approved, not pulled by
    /// a report, whose version is listed and still the picture that was approved; the emotes on
    /// the other side are listed ones. Empty for an emote you can't see as anyone.
    #[graphql(complexity = "10 + child_complexity")]
    async fn emote_seasonal(&self, ctx: &Context<'_>, id: String) -> Result<EmoteSeasonal> {
        seasonal::emote_seasonal(state(ctx), &id)
            .await
            .map_err(api_error)
    }

    /// Whether you may suggest seasonal versions now: accounts at least 14 days old in good
    /// standing (no upload or report hold, standing not below zero, roles allow uploading),
    /// under 20 pending suggestions and 40 a day. Signed in.
    async fn seasonal_permit(&self, ctx: &Context<'_>) -> Result<SeasonalPermit> {
        let caller = caller(ctx)?;
        seasonal::permit(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// One section of the Seasonal review tab: `PENDING` and `SECOND_APPROVAL` oldest first,
    /// `REPORTED` by report time, `DECIDED` newest first. Needs `seasonal.review`. `perPage` is
    /// 1 to 100, default 50.
    async fn seasonal_queue(
        &self,
        ctx: &Context<'_>,
        #[graphql(default_with = "SeasonalQueueSection::Pending")] section: SeasonalQueueSection,
        #[graphql(default = 1)] page: u32,
        #[graphql(default = 50)] per_page: u32,
    ) -> Result<SeasonalLinkPage> {
        let caller = caller(ctx)?;
        review::queue(state(ctx), caller, section, page, per_page)
            .await
            .map_err(api_error)
    }

    /// One link with its family, reports and the version's other links; null for an unknown ID.
    /// Needs `seasonal.review`.
    async fn seasonal_link(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<Option<SeasonalLinkDetail>> {
        let caller = caller(ctx)?;
        review::link(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// How many links each section of the Seasonal review tab holds. Needs `seasonal.review`.
    async fn seasonal_counts(&self, ctx: &Context<'_>) -> Result<SeasonalCounts> {
        let caller = caller(ctx)?;
        review::counts(state(ctx), caller).await.map_err(api_error)
    }

    /// The family (copies of one emote) the emote is in; null when it has none. Needs
    /// `seasonal.review`.
    async fn emote_family(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
    ) -> Result<Option<EmoteFamily>> {
        let caller = caller(ctx)?;
        families::of_emote(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }

    /// Emotes that may be copies of the emote and its family: the same file, or a similar name
    /// whose picture is within 8 dHash bits. At most 24, same file first, then closest. Nothing
    /// joins without a moderator. Needs `seasonal.review`.
    async fn emote_family_suggestions(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
    ) -> Result<Vec<FamilySuggestion>> {
        let caller = caller(ctx)?;
        families::suggestions(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SeasonalMutation;

#[Object]
impl SeasonalMutation {
    /// Say `versionId` is the `season` version of `originalId`. It waits for review by a
    /// moderator; until approved nobody sees it. Signed in; the account needs to be 14 days old
    /// (`account_too_new`) and in good standing (`not_in_good_standing`); 10 an hour per account,
    /// 30 per IP (`rate_limited`); 20 pending and 40 a day (`too_many_seasonal_links`).
    /// `unknown_season`, `not_found` (an emote you can't see, or a private one),
    /// `version_in_family` (the original or one of its copies), `version_same_file`,
    /// `link_exists`. Audited.
    async fn suggest_seasonal_version(
        &self,
        ctx: &Context<'_>,
        input: SuggestSeasonalInput,
    ) -> Result<SeasonalLink> {
        let caller = caller(ctx)?;
        seasonal::suggest(state(ctx), caller, client_ip(ctx), &input)
            .await
            .map_err(api_error)
    }

    /// Report a seasonal version shown on an emote page (1 to 500 characters, `bad_reason`). It
    /// is hidden at once until a moderator looks at it. The same rules and hourly cap as emote
    /// reports; one open report per link (`already_reported`). Signed in.
    async fn report_seasonal_link(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        reports::report(state(ctx), caller, &id, &reason)
            .await
            .map_err(api_error)
    }

    /// Approve a pending link. A similarity below 70 (or none) needs two different moderators:
    /// the first approval keeps it pending, the same moderator can't give the second
    /// (`second_moderator_needed`). Never your own link or version (`own_link`); only once the
    /// version's public listing is approved (`version_not_listed`) and its picture is the one the
    /// link was made with (`version_file_changed`). Needs `seasonal.review`. Audited; the creator
    /// is told.
    async fn approve_seasonal_link(&self, ctx: &Context<'_>, id: String) -> Result<SeasonalLink> {
        let caller = caller(ctx)?;
        review::approve(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Reject a pending or approved link, with an optional reason (1 to 500 characters). Its
    /// open reports close; the version keeps its own approval and nobody's standing changes.
    /// Never your own link or version (`own_link`). Needs `seasonal.review`. Audited; the
    /// creator is told.
    async fn reject_seasonal_link(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: Option<String>,
    ) -> Result<SeasonalLink> {
        let caller = caller(ctx)?;
        review::reject(state(ctx), caller, &id, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Point a live link at another season or original. It goes back to review with every
    /// approval gone. Never your own link or version (`own_link`). Needs `seasonal.review`.
    /// Audited.
    async fn update_seasonal_link(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: SeasonalLinkChange,
    ) -> Result<SeasonalLink> {
        let caller = caller(ctx)?;
        review::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Keep a reported link: it is shown again and its open reports close
    /// (`link_not_reported` without any). Needs `seasonal.review`. Audited.
    async fn keep_seasonal_link(&self, ctx: &Context<'_>, id: String) -> Result<SeasonalLink> {
        let caller = caller(ctx)?;
        review::keep(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Add `memberId` to the family of `emoteId` (made when it has none). `family_conflict`
    /// when it is in another family, `version_in_family` when it is a version linked to this
    /// family, `family_full` past 200. Needs `seasonal.review`. Audited.
    async fn add_emote_family_member(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
        member_id: String,
    ) -> Result<EmoteFamily> {
        let caller = caller(ctx)?;
        families::add(state(ctx), caller, &emote_id, &member_id)
            .await
            .map_err(api_error)
    }

    /// Take the emote out of its family; the family's links stay. Needs `seasonal.review`.
    /// Audited.
    async fn remove_emote_family_member(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
    ) -> Result<EmoteFamily> {
        let caller = caller(ctx)?;
        families::remove(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }

    /// Merge the family of `fromEmoteId` into the family of `intoEmoteId`, members and links.
    /// Needs `seasonal.review`. Audited.
    async fn merge_emote_families(
        &self,
        ctx: &Context<'_>,
        into_emote_id: String,
        from_emote_id: String,
    ) -> Result<EmoteFamily> {
        let caller = caller(ctx)?;
        families::merge(state(ctx), caller, &into_emote_id, &from_emote_id)
            .await
            .map_err(api_error)
    }

    /// Add a season (`bad_season`, `season_key_taken`). Needs `seasons.manage`. Audited.
    async fn create_season(&self, ctx: &Context<'_>, input: SeasonInput) -> Result<Season> {
        let caller = caller(ctx)?;
        seasons::create(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Rename a season, change or remove its default window, or retire it (no new links).
    /// Needs `seasons.manage`. Audited.
    async fn update_season(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: SeasonUpdate,
    ) -> Result<Season> {
        let caller = caller(ctx)?;
        seasons::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Set a season's dates for one year (`YYYY-MM-DD`, both included, starting in `year`, at
    /// most 93 days). Needs `seasons.manage`. Audited.
    async fn set_season_year(
        &self,
        ctx: &Context<'_>,
        id: String,
        year: i32,
        starts_on: String,
        ends_on: String,
    ) -> Result<Season> {
        let caller = caller(ctx)?;
        seasons::set_year(state(ctx), caller, &id, year, &starts_on, &ends_on)
            .await
            .map_err(api_error)
    }

    /// Delete a season for good, with its links and their reports (the emotes stay). Returns
    /// how many links went. Needs `seasons.manage`. Audited.
    async fn delete_season(&self, ctx: &Context<'_>, id: String) -> Result<i32> {
        let caller = caller(ctx)?;
        seasons::delete(state(ctx), caller, &id)
            .await
            .map(|links| i32::try_from(links).unwrap_or(i32::MAX))
            .map_err(api_error)
    }

    /// Remove a season's dates for one year (`not_found` when none are set). Needs
    /// `seasons.manage`. Audited.
    async fn clear_season_year(&self, ctx: &Context<'_>, id: String, year: i32) -> Result<Season> {
        let caller = caller(ctx)?;
        seasons::clear_year(state(ctx), caller, &id, year)
            .await
            .map_err(api_error)
    }
}
