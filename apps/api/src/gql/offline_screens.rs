//! GraphQL: animated offline screens (ADR 0093). Uploading is
//! `POST /v1/me/offline-screen/uploads` and its `finalize`.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    AdminOfflineScreen, BlockedPictures, MyOfflineScreens, OfflineScreenPage, OfflineScreenTab,
};

use super::{api_error, caller, state};
use crate::offline_screens;

#[derive(Default)]
pub struct OfflineScreenQuery;

#[Object]
impl OfflineScreenQuery {
    /// Your offline screens: the one set and where it shows, the last 3 finished ones, an upload
    /// in progress, whether you may upload, and the upload rules. Poll it while an upload is
    /// `CHECKING` or `CONVERTING`.
    async fn my_offline_screens(&self, ctx: &Context<'_>) -> Result<MyOfflineScreens> {
        let caller = caller(ctx)?;
        offline_screens::mine(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// An account's offline screen and its running stop on uploading, for staff. Needs
    /// `users.view`, `offline_screens.remove` or `offline_screens.restrict`.
    async fn account_offline_screen(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<AdminOfflineScreen> {
        let caller = caller(ctx)?;
        offline_screens::admin(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// The staff queue: finished screens, reported ones, or removals. `after` is the `next` of the
    /// page before; `perPage` is 1 to 100, default 50. Needs `offline_screens.remove` or
    /// `offline_screens.restrict`.
    async fn offline_screen_queue(
        &self,
        ctx: &Context<'_>,
        tab: OfflineScreenTab,
        after: Option<String>,
        per_page: Option<u32>,
    ) -> Result<OfflineScreenPage> {
        let caller = caller(ctx)?;
        offline_screens::queue(state(ctx), caller, tab, after.as_deref(), per_page)
            .await
            .map_err(api_error)
    }

    /// How many screens have open reports (the queue's `REPORTED` tab). Needs
    /// `offline_screens.remove` or `offline_screens.restrict`.
    async fn reported_offline_screens(&self, ctx: &Context<'_>) -> Result<i64> {
        let caller = caller(ctx)?;
        offline_screens::reported_count(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// The offline screen files staff removed, which can't be uploaded again: newest 100 first and
    /// how many there are. Needs `offline_screens.remove`.
    async fn blocked_offline_screens(&self, ctx: &Context<'_>) -> Result<BlockedPictures> {
        let caller = caller(ctx)?;
        offline_screens::blocked_list(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct OfflineScreenMutation;

#[Object]
impl OfflineScreenMutation {
    /// Show one of your offline screens (needs a subscription, `subscription_required`), or none
    /// with `id` null: the history is kept. One still converting shows once it is ready.
    async fn set_offline_screen(
        &self,
        ctx: &Context<'_>,
        id: Option<String>,
    ) -> Result<MyOfflineScreens> {
        let caller = caller(ctx)?;
        offline_screens::set_current(state(ctx), caller, id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Whether your offline screen shows on your Twitch and Kick channels. One left out stays as
    /// it is.
    async fn set_offline_screen_platforms(
        &self,
        ctx: &Context<'_>,
        twitch: Option<bool>,
        kick: Option<bool>,
    ) -> Result<MyOfflineScreens> {
        let caller = caller(ctx)?;
        offline_screens::set_platforms(state(ctx), caller, twitch, kick)
            .await
            .map_err(api_error)
    }

    /// Delete one of your offline screens, or cancel the upload in progress. Deleting the one set
    /// leaves you with none.
    async fn delete_offline_screen(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<MyOfflineScreens> {
        let caller = caller(ctx)?;
        offline_screens::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Report another account's offline screen, with a reason. Not your own. At most 10 reports an
    /// hour in all, one open report per screen.
    async fn report_offline_screen(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        offline_screens::report(state(ctx), caller, &id, &reason)
            .await
            .map_err(api_error)
    }

    /// Remove an account's offline screen (needs `offline_screens.remove`): the one with `id`, or
    /// the one set. The same screen goes from every account that has it, the files are deleted and
    /// purged, the file is blocked from being uploaded again (`liftOfflineScreenBlock` undoes
    /// that), and the owner is told. False when there was none. Audited.
    async fn remove_account_offline_screen(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        id: Option<String>,
        reason: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        offline_screens::remove(state(ctx), caller, &account_id, id.as_deref(), &reason)
            .await
            .map_err(api_error)
    }

    /// Stop an account uploading offline screens (needs `offline_screens.restrict`), for good or
    /// `until` a time (RFC 3339, at most 10 years). An upload in progress is cancelled. With
    /// `removeCurrent` the one set is removed too (needs `offline_screens.remove`). Replaces a
    /// running one. Audited.
    async fn restrict_offline_screen_uploads(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: String,
        until: Option<String>,
        remove_current: Option<bool>,
    ) -> Result<AdminOfflineScreen> {
        let caller = caller(ctx)?;
        offline_screens::restrict(
            state(ctx),
            caller,
            &account_id,
            until.as_deref(),
            &reason,
            remove_current.unwrap_or(false),
        )
        .await
        .map_err(api_error)
    }

    /// Lift an account's stop on uploading offline screens (needs `offline_screens.restrict`).
    /// Audited.
    async fn lift_offline_screen_restriction(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: Option<String>,
    ) -> Result<AdminOfflineScreen> {
        let caller = caller(ctx)?;
        offline_screens::lift(state(ctx), caller, &account_id, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Lift the block on an offline screen file by its hash (64 hex digits): it can be uploaded
    /// again. False when it wasn't blocked. Needs `offline_screens.remove`. Audited.
    async fn lift_offline_screen_block(&self, ctx: &Context<'_>, sha256: String) -> Result<bool> {
        let caller = caller(ctx)?;
        offline_screens::lift_block(state(ctx), caller, &sha256)
            .await
            .map_err(api_error)
    }
}
