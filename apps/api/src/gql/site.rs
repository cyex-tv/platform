//! GraphQL: site.

use async_graphql::{Context, Object, Result};

use super::{api_error, caller, caller_opt, state};
use crate::{site, staff_messages};
use cyex_tv_shared::model::{
    AccountCollection, Announcement, AnnouncementInput, AnnouncementType, NotificationPref,
    OwnRestriction, Platform, PublicRestriction, SentStaffMessage, StaffMessage, StaffMessageInput,
    StaffMessageRecipient,
};

#[derive(Default)]
pub struct SiteQuery;

#[Object]
impl SiteQuery {
    /// The API's version, build, where its limits are published (the `limits` field) and what
    /// is deprecated, with the sunset date of each. Public. Same as `GET /v1/meta`.
    async fn meta(&self) -> crate::meta::ApiMeta {
        crate::meta::meta()
    }

    /// The platforms sign-in is set up for on this server, so the site only offers those.
    /// Twitch and Kick come first, Discord (sign-in only, no channel) last. Public.
    async fn sign_in_platforms(&self, ctx: &Context<'_>) -> Vec<Platform> {
        let cfg = state(ctx).auth.config();
        [
            (Platform::Twitch, cfg.twitch.is_some()),
            (Platform::Kick, cfg.kick.is_some()),
            (Platform::Discord, cfg.discord.is_some()),
        ]
        .into_iter()
        .filter_map(|(platform, on)| on.then_some(platform))
        .collect()
    }

    /// The site announcement shown under the header right now, or null. Public; shared for a few
    /// seconds, so a change shows within that.
    async fn active_announcement(&self, ctx: &Context<'_>) -> Result<Option<Announcement>> {
        site::active(state(ctx)).await.map_err(api_error)
    }

    /// The pop-ups to show when the site opens, newest first (at most 5). The site shows one at
    /// a time and remembers which a visitor closed. Public; shared like `activeAnnouncement`.
    async fn active_popups(&self, ctx: &Context<'_>) -> Result<Vec<Announcement>> {
        site::active_popups(state(ctx)).await.map_err(api_error)
    }

    /// Every site announcement, newest first (the latest 50), ended ones too. Needs
    /// `site.announce`.
    async fn announcements(&self, ctx: &Context<'_>) -> Result<Vec<Announcement>> {
        let caller = caller(ctx)?;
        site::list(state(ctx), caller).await.map_err(api_error)
    }

    /// Every notification kind and what you chose for it: created at all (`notify`) and popping
    /// up on the website (`toast`). `required` kinds always notify.
    async fn my_notification_prefs(&self, ctx: &Context<'_>) -> Result<Vec<NotificationPref>> {
        let caller = caller(ctx)?;
        site::my_notification_prefs(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// Whether an account is restricted and whether that ends by itself, or null. Public: never
    /// what for, why or until when. A whole restricted account answers too, though nothing else
    /// of it is public; an unknown or deleted one is null.
    #[graphql(complexity = "10 + child_complexity")]
    async fn public_restriction(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Option<PublicRestriction>> {
        staff_messages::public_restriction(state(ctx), &account_id)
            .await
            .map_err(api_error)
    }

    /// The restrictions running on your own account, with when each ends. Website only.
    async fn my_restrictions(&self, ctx: &Context<'_>) -> Result<Vec<OwnRestriction>> {
        let caller = caller(ctx)?;
        staff_messages::my_restrictions(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// What staff wrote to you that still shows as a banner or a pop-up, newest first (at most
    /// 10). Website only.
    async fn my_staff_messages(&self, ctx: &Context<'_>) -> Result<Vec<StaffMessage>> {
        let caller = caller(ctx)?;
        staff_messages::mine(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// The messages staff sent, newest first, 50 at a time (`before`: the last one's `id`); with
    /// `accountId` only those to that account. Needs `users.messages_view`.
    #[graphql(complexity = "10 + child_complexity")]
    async fn staff_messages(
        &self,
        ctx: &Context<'_>,
        before: Option<String>,
        account_id: Option<String>,
    ) -> Result<Vec<SentStaffMessage>> {
        let caller = caller(ctx)?;
        staff_messages::sent(state(ctx), caller, before.as_deref(), account_id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Whom a message went to and when each saw it. Needs `users.messages_view`.
    #[graphql(complexity = "10 + child_complexity")]
    async fn staff_message_recipients(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<Vec<StaffMessageRecipient>> {
        let caller = caller(ctx)?;
        staff_messages::recipients(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// The badges and paints an account owns, with since when and how each came (staff, the
    /// shop, a code, an event); never who gave it, why or what it cost. Null unless the account
    /// shows its collection (`AccountProfile.collectionPublic`); the account itself always sees
    /// its own.
    async fn account_collection(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Option<AccountCollection>> {
        site::collection(state(ctx), caller_opt(ctx), &account_id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SiteMutation;

#[Object]
impl SiteMutation {
    /// Put an announcement up: one line, a kind, where it shows (`types`: banner under the
    /// header, pop-up, inbox; banner when left out), an optional link, emote or badge, start and
    /// end. A pop-up or inbox message needs a `title`. Needs `site.announce`; audited.
    async fn create_announcement(
        &self,
        ctx: &Context<'_>,
        input: AnnouncementInput,
    ) -> Result<Announcement> {
        let caller = caller(ctx)?;
        site::create(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Replace every field of an announcement that hasn't ended. Needs `site.announce`; audited.
    async fn update_announcement(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: AnnouncementInput,
    ) -> Result<Announcement> {
        let caller = caller(ctx)?;
        site::update(state(ctx), caller, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Write to 1 to 100 accounts: in their inbox, as a banner or as a pop-up when they next open
    /// the site, one or more. They read who wrote it only with `showSender`. 60 an hour
    /// (`rate_limited`). Needs `users.message`; audited.
    async fn send_staff_message(
        &self,
        ctx: &Context<'_>,
        input: StaffMessageInput,
    ) -> Result<SentStaffMessage> {
        let caller = caller(ctx)?;
        staff_messages::send(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Take a message back: it leaves every inbox, banner and pop-up. False when it was already.
    /// Needs `users.messages_withdraw`; audited.
    async fn withdraw_staff_message(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        staff_messages::withdraw(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Close a message staff wrote to you where it shows (`BANNER` or `POPUP`); its inbox item
    /// counts as read. Website only.
    async fn close_staff_message(
        &self,
        ctx: &Context<'_>,
        id: String,
        place: AnnouncementType,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        staff_messages::close(state(ctx), caller, &id, place)
            .await
            .map_err(api_error)
    }

    /// End an announcement now. Needs `site.announce`; audited.
    async fn end_announcement(&self, ctx: &Context<'_>, id: String) -> Result<Announcement> {
        let caller = caller(ctx)?;
        site::end(state(ctx), caller, &id).await.map_err(api_error)
    }
}
