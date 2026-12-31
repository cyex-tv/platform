//! GraphQL: moderation.

use async_graphql::{Context, Object, Result, SimpleObject};
use cyex_tv_shared::model::{
    AccountReports, AccountStatus, BatchOutcome, Emote, FileEmote, Report, ReportAction,
    ReportQueue,
};

use super::{api_error, caller, state};
use crate::moderation::Seen;
use crate::{abuse, review, staff};

/// An emote as `takedownEmote` left it, and what went with it.
#[derive(SimpleObject)]
pub struct TakenDownEmote {
    #[graphql(flatten)]
    emote: Emote,
    /// Other accounts' emotes made from the same file: they were taken down too. At most 50.
    same_file: Vec<FileEmote>,
}

#[derive(Default)]
pub struct ModerationQuery;

#[Object]
impl ModerationQuery {
    /// Open reports on emotes and profile pictures, oldest first. Needs `emotes.review`,
    /// `emotes.takedown` or `reports.manage`. `perPage` is 1 to 100,
    /// default 50.
    async fn report_queue(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<ReportQueue> {
        let caller = caller(ctx)?;
        abuse::queue(state(ctx), caller, page, per_page)
            .await
            .map_err(api_error)
    }

    /// Reports about an account's emotes and the ones it filed, newest first, at most 50 each.
    /// Needs `emotes.review` or `emotes.takedown`.
    async fn account_reports(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<AccountReports> {
        let caller = caller(ctx)?;
        abuse::account_reports(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Every emote made from the file with this sha256 (64 hex digits: the folder in its CDN
    /// address), in any state and deleted ones included, newest first, at most 50: whose picture
    /// a CDN address shows. Needs `emotes.review`, `emotes.takedown` or `reports.manage`.
    async fn emotes_of_file(&self, ctx: &Context<'_>, sha256: String) -> Result<Vec<FileEmote>> {
        let caller = caller(ctx)?;
        abuse::emotes_of_file(state(ctx), caller, &sha256)
            .await
            .map_err(api_error)
    }

    /// The picture files a takedown blocked from being uploaded as an emote, newest first, or with
    /// `sha256` (64 hex digits) that file's entry. Needs `emotes.blocks_view`. `perPage` is 1 to
    /// 100, default 50.
    async fn blocked_emote_files(
        &self,
        ctx: &Context<'_>,
        sha256: Option<String>,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<abuse::BlockedEmoteFiles> {
        let caller = caller(ctx)?;
        abuse::blocked_files(state(ctx), caller, sha256.as_deref(), page, per_page)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct ModerationMutation;

#[Object]
impl ModerationMutation {
    /// Dismiss up to 100 open reports with one optional note, in one step, one audit row each.
    /// Reports already resolved are listed in `failed`. Takedowns stay one at a time
    /// (`resolveReport`). Needs `emotes.review`, `emotes.takedown` or `reports.manage`.
    async fn dismiss_reports(
        &self,
        ctx: &Context<'_>,
        ids: Vec<String>,
        note: Option<String>,
    ) -> Result<BatchOutcome> {
        let caller = caller(ctx)?;
        abuse::dismiss_many(state(ctx), caller, &ids, note.as_deref())
            .await
            .map_err(api_error)
    }

    /// Replace the review queue's ready reject reasons (0 to 12, each 1 to 200 characters, in
    /// order). Needs `review.settings`. Audited.
    async fn set_review_reasons(
        &self,
        ctx: &Context<'_>,
        reasons: Vec<String>,
    ) -> Result<Vec<String>> {
        let caller = caller(ctx)?;
        review::set_reasons(state(ctx), caller, &reasons)
            .await
            .map_err(api_error)
    }

    /// Report an emote you can see, with a reason. At most 10 an hour, one open report per emote.
    async fn report_emote(&self, ctx: &Context<'_>, id: String, reason: String) -> Result<Report> {
        let caller = caller(ctx)?;
        abuse::report(state(ctx), caller, &id, &reason)
            .await
            .map_err(api_error)
    }

    /// Report another account's custom profile picture (the one everyone sees now), with a
    /// reason. Not your own. At most 10 reports an hour in all, one open report per picture.
    /// The report stays with that picture if the account switches to another.
    async fn report_picture(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: String,
    ) -> Result<Report> {
        let caller = caller(ctx)?;
        abuse::report_picture(state(ctx), caller, &account_id, &reason)
            .await
            .map_err(api_error)
    }

    /// Dismiss a report; take its emote's picture down with every emote made from it (`TAKE_DOWN`,
    /// `emotes.takedown`); deny the reported emote's public listing while it waits for review
    /// (`REJECT_EMOTE`, `emotes.review`) or delete it alone (`DELETE_EMOTE`, `emotes.delete_any`);
    /// or remove its profile picture or offline screen and block the file from being uploaded again
    /// (`REMOVE_PICTURE`, `avatars.remove` or `offline_screens.remove`). The owner reads the
    /// `note`, never the reporter's words. `seenName` and `seenTags` (optional) say what the
    /// emote's name and tags were when you saw it: `REJECT_EMOTE` is refused (`not_pending`) when
    /// they changed since, as in `rejectEmote`; the other actions don't read them. Needs
    /// `emotes.review`, `emotes.takedown` or `reports.manage`. Audited.
    async fn resolve_report(
        &self,
        ctx: &Context<'_>,
        id: String,
        action: ReportAction,
        note: Option<String>,
        seen_name: Option<String>,
        seen_tags: Option<Vec<String>>,
    ) -> Result<Report> {
        let caller = caller(ctx)?;
        let seen = Seen {
            name: seen_name.as_deref(),
            tags: seen_tags.as_deref(),
        };
        abuse::resolve(state(ctx), caller, &id, action, note.as_deref(), seen)
            .await
            .map_err(api_error)
    }

    /// Take an emote's image down everywhere: out of every set, its file blocked and deleted,
    /// its owners told, every other emote made from the file (`sameFile`) included. Works in any
    /// state, also for a deleted or merged emote. Needs `emotes.takedown`. Audited.
    async fn takedown_emote(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: String,
    ) -> Result<TakenDownEmote> {
        let caller = caller(ctx)?;
        let (emote, same_file) = abuse::takedown_with_others(state(ctx), caller, &id, &reason)
            .await
            .map_err(api_error)?;
        Ok(TakenDownEmote { emote, same_file })
    }

    /// Take a file off the block list (`blockedEmoteFiles`), with an optional reason: it can be
    /// uploaded again. Emotes that were taken down stay down. Needs `emotes.blocks_lift`. False
    /// when it wasn't on the list. Audited.
    async fn lift_emote_file_block(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: Option<String>,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        abuse::lift_block(state(ctx), caller, &id, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Add a staff note to an account (1 to 2000 characters). Needs `users.notes`. Audited.
    async fn add_staff_note(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        body: String,
    ) -> Result<cyex_tv_shared::model::StaffNote> {
        let caller = caller(ctx)?;
        staff::add_note(state(ctx), caller, &account_id, &body)
            .await
            .map_err(api_error)
    }

    /// Delete a staff note: its author may, and the owner. False if it was gone. Audited.
    async fn delete_staff_note(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        staff::delete_note(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Restrict an account with a reason, for good or `until` a time: no uploads
    /// (`users.restrict_uploads`), no reports or tickets (`users.restrict_tickets`), no bug
    /// reports (`users.restrict_bug_reports`), or a full block that ends its sessions
    /// (`users.block`); `users.restrict` does them all. A running
    /// restriction of the same kind is replaced. The owner, and accounts whose highest role is at
    /// or above yours, are protected. Audited.
    async fn place_restriction(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        input: cyex_tv_shared::model::RestrictionInput,
    ) -> Result<AccountStatus> {
        let caller = caller(ctx)?;
        abuse::place(state(ctx), caller, &account_id, &input)
            .await
            .map_err(api_error)
    }

    /// Lift a restriction early, with an optional reason. Needs the same permission as placing
    /// it. Audited.
    async fn lift_restriction(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        kind: cyex_tv_shared::model::RestrictionKind,
        reason: Option<String>,
    ) -> Result<AccountStatus> {
        let caller = caller(ctx)?;
        abuse::lift(state(ctx), caller, &account_id, kind, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Block an account's uploads, or the whole account, for good and without a reason (see
    /// `placeRestriction` for timed ones). Needs `users.restrict`, or `users.restrict_uploads` /
    /// `users.block` for the one you change; the owner is protected. Audited.
    async fn restrict_account(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        uploads_blocked: Option<bool>,
        blocked: Option<bool>,
    ) -> Result<AccountStatus> {
        let caller = caller(ctx)?;
        abuse::restrict(state(ctx), caller, &account_id, uploads_blocked, blocked)
            .await
            .map_err(api_error)
    }
}
