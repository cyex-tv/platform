//! GraphQL: review.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    ApprovalsInput, AuditEntry, BatchOutcome, DuplicateCandidate, Emote, EmoteNote,
    EmoteSlotChange, EmoteSlotPreview, EmoteSlotSettings, EmoteSlotSettingsInput, EmoteVisibility,
    KarmaHistory, LoginMatch, NameRules, ReviewQueue, ReviewQueueFacets, ReviewQueueFilter,
    ReviewQueueOrder, ReviewVerdict, StandingSettings, StandingSettingsInput, UploaderKarma,
};
use cyex_tv_shared::permissions;

use super::{api_error, caller, caller_opt, heavy_read, state};
use crate::moderation::{Seen, SeenEmote};
use crate::{idempotency, karma, moderation, review, standing};

#[derive(Default)]
pub struct ReviewQuery;

#[Object]
impl ReviewQuery {
    /// Every permission name a role can hold.
    async fn permissions(&self) -> Vec<String> {
        permissions::ALL.iter().map(|p| (*p).to_owned()).collect()
    }

    /// Pending emotes, private ones with the rest (ADR 0042): subscribers' uploads first, then
    /// everyone else's, each group newest first (`order: OLDEST` for oldest first). Needs
    /// `emotes.review` (the `PERSONAL` tab also takes `emotes.review_personal`). `perPage` is 1
    /// to 100, default 50. With `filter`: one tab (pending, resolved, or the personal queue, ADR
    /// 0039), a search by name or uploader, a personal-use state, and a sort (`filter.descending`,
    /// when given, wins over `order`). A cursor only works for the same filter and order (`bad_cursor`).
    /// Pass a page's `next` as `after` for the page after it (cursor paging, ADR 0030; `page` is
    /// ignored then, and nothing is shown twice or skipped when rows are added meanwhile).
    async fn review_queue(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
        filter: Option<ReviewQueueFilter>,
        after: Option<String>,
        #[graphql(default_with = "Some(ReviewQueueOrder::Newest)")] order: Option<ReviewQueueOrder>,
    ) -> Result<ReviewQueue> {
        let caller = caller(ctx)?;
        moderation::review_queue(
            state(ctx),
            caller,
            page,
            per_page,
            filter.as_ref(),
            // An explicit null is the default too.
            order.unwrap_or_default(),
            after.as_deref(),
        )
        .await
        .map_err(api_error)
    }

    /// How the emotes `reviewQueue(filter:)` would list split by upload region, upload country
    /// and name script (ADR 0046), most first, for the queue's filter chips. Each list ignores its
    /// own filter (regions and countries ignore `country` and `region`, scripts ignore `script`).
    /// The same permissions as `reviewQueue`.
    async fn review_queue_facets(
        &self,
        ctx: &Context<'_>,
        filter: Option<ReviewQueueFilter>,
    ) -> Result<ReviewQueueFacets> {
        let caller = caller(ctx)?;
        moderation::review_queue_facets(state(ctx), caller, filter.as_ref())
            .await
            .map_err(api_error)
    }

    /// Emotes that may duplicate one in the review queue: the same file (sha256) first, then
    /// similar names, closest first; at most 12, any state but deleted. Needs `emotes.review`.
    async fn emote_duplicates(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
    ) -> Result<Vec<DuplicateCandidate>> {
        let caller = caller(ctx)?;
        review::duplicates(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }

    /// Public emotes already made from the file with this sha256 (64 hex digits), oldest first,
    /// at most 3: the upload form asks before sending, so it can say "looks like" (it never
    /// blocks). Signed in.
    async fn emotes_with_same_file(&self, ctx: &Context<'_>, sha256: String) -> Result<Vec<Emote>> {
        caller(ctx)?;
        heavy_read(ctx)?;
        review::same_file(state(ctx), &sha256)
            .await
            .map_err(api_error)
    }

    /// The ready reject reasons the review queue offers, in order. Needs `emotes.review` or
    /// `review.settings`.
    async fn review_reasons(&self, ctx: &Context<'_>) -> Result<Vec<String>> {
        let caller = caller(ctx)?;
        review::reasons(state(ctx), caller).await.map_err(api_error)
    }

    /// Accounts for up to 100 pasted logins (`name`, `@name`, `twitch:name` or `kick:name`), in
    /// order, each with the account or why there is none (`not_found`, `ambiguous`,
    /// `bad_login`, `unavailable`). For grants to many at once: needs `cosmetics.grant`, `roles.assign`,
    /// `roles.manage` or `users.view`.
    async fn accounts_by_login(
        &self,
        ctx: &Context<'_>,
        logins: Vec<String>,
    ) -> Result<Vec<LoginMatch>> {
        let caller = caller(ctx)?;
        review::accounts_by_login(state(ctx), caller, &logins)
            .await
            .map_err(api_error)
    }

    /// Your standing as an uploader (ADR 0041): points, streak, what the next approval adds, and
    /// whether your uploads are listed without waiting for review. Signed in.
    async fn my_karma(&self, ctx: &Context<'_>) -> Result<UploaderKarma> {
        let caller = caller(ctx)?;
        karma::mine(state(ctx), caller).await.map_err(api_error)
    }

    /// An account's standing as an uploader (ADR 0041). Public (amendment 2): anyone, signed in
    /// or not. A deleted or blocked account is `not_found`, except for itself and staff with
    /// `users.karma`.
    async fn account_karma(&self, ctx: &Context<'_>, account_id: String) -> Result<UploaderKarma> {
        karma::account(state(ctx), caller_opt(ctx), &account_id)
            .await
            .map_err(api_error)
    }

    /// The upload standing rules everyone is held to now (ADR 0070): the points for instant
    /// approval, the floor, what approvals add and what denials, removals and time take. Public;
    /// `updatedBy` only for callers with `standing.settings`.
    async fn standing_settings(&self, ctx: &Context<'_>) -> Result<StandingSettings> {
        standing::settings(state(ctx), caller_opt(ctx))
            .await
            .map_err(api_error)
    }

    /// The default upload standing rules (ADR 0070), for "Reset to defaults". Public.
    async fn standing_settings_defaults(&self) -> StandingSettings {
        standing::defaults()
    }

    /// How many emote slots channel sets start with, and what subscribed months add (ADR 0103).
    /// Public; `updatedBy` only for callers with `slots.view` or `slots.manage`.
    async fn emote_slot_settings(&self, ctx: &Context<'_>) -> Result<EmoteSlotSettings> {
        crate::emote_slots::settings(state(ctx), caller_opt(ctx))
            .await
            .map_err(api_error)
    }

    /// How many accounts and channel sets these emote slot settings would raise, without saving
    /// them (ADR 0103). Needs `slots.view` or `slots.manage`.
    async fn emote_slot_preview(
        &self,
        ctx: &Context<'_>,
        input: EmoteSlotSettingsInput,
    ) -> Result<EmoteSlotPreview> {
        let caller = caller(ctx)?;
        crate::emote_slots::preview(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// What emote names may be made of now (ADR 0071): the scripts (and whether each is on),
    /// and the symbols. Public; `updatedBy` only for callers with `names.settings`.
    async fn name_rules(&self, ctx: &Context<'_>) -> Result<NameRules> {
        crate::name_settings::rules(state(ctx), caller_opt(ctx))
            .await
            .map_err(api_error)
    }

    /// An account's "Instant approval" flag (ADR 0041, amendment 2; see `setInstantApproval`).
    /// Needs `uploads.grant_instant` or `users.karma`.
    async fn account_instant_approval(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<cyex_tv_shared::model::InstantApprovalFlag> {
        let caller = caller(ctx)?;
        karma::instant_flag(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Your recent karma changes, newest first, and your points over that time (ADR 0041,
    /// amendment 1). Signed in. `first` is 1 to 200, default 50.
    async fn my_karma_history(
        &self,
        ctx: &Context<'_>,
        first: Option<i32>,
    ) -> Result<KarmaHistory> {
        let caller = caller(ctx)?;
        karma::my_history(state(ctx), caller, first)
            .await
            .map_err(api_error)
    }

    /// An account's recent karma changes and its points over that time. Public, as
    /// `accountKarma`; emotes that are private or not approved are only named for the account
    /// itself and staff with `users.karma`. `first` is 1 to 200, default 50.
    async fn account_karma_history(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        first: Option<i32>,
    ) -> Result<KarmaHistory> {
        karma::account_history(state(ctx), caller_opt(ctx), &account_id, first)
            .await
            .map_err(api_error)
    }

    /// Reviewers' notes on an emote, newest first (the latest 200). Needs `emotes.review`.
    async fn emote_notes(&self, ctx: &Context<'_>, emote_id: String) -> Result<Vec<EmoteNote>> {
        let caller = caller(ctx)?;
        moderation::notes(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }

    /// What happened to one emote, newest first: the latest 100 audit entries about it
    /// (upload, edits, reviews, notes, takedowns). Needs `emotes.review`.
    async fn emote_history(&self, ctx: &Context<'_>, emote_id: String) -> Result<Vec<AuditEntry>> {
        let caller = caller(ctx)?;
        moderation::history(state(ctx), caller, &emote_id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct ReviewMutation;

#[Object]
impl ReviewMutation {
    /// Approve a pending emote's public listing (ADR 0039; personal use waits in its own queue, or
    /// use `reviewApprovals`). Needs `emotes.review`. Audited. With `visibility`: `UNLISTED`
    /// denies the listing instead (the emote can still be used), `PRIVATE` / `PUBLIC` also set
    /// the private flag. `seenName` and `seenTags` (both optional) are the emote's name and all
    /// its tags as you saw them: changed since, it isn't approved (`not_pending`).
    /// `idempotencyKey` (optional UUID): a retry with it within 24 hours answers what the first
    /// approval did instead of `not_pending`.
    async fn approve_emote(
        &self,
        ctx: &Context<'_>,
        id: String,
        visibility: Option<EmoteVisibility>,
        seen_name: Option<String>,
        seen_tags: Option<Vec<String>>,
        idempotency_key: Option<String>,
    ) -> Result<Emote> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let request = serde_json::json!({
            "id": id.trim(),
            "visibility": visibility.map(|v| format!("{v:?}")),
            "seenName": seen_name,
            "seenTags": seen_tags,
        });
        let seen = Seen {
            name: seen_name.as_deref(),
            tags: seen_tags.as_deref(),
        };
        idempotency::once(
            state,
            caller,
            idempotency::op::APPROVE_EMOTE,
            idempotency_key.as_deref(),
            request,
            || moderation::approve(state, caller, &id, visibility, seen),
        )
        .await
        .map_err(api_error)
    }

    /// Reset an account's uploader standing (ADR 0041) to 0 points and no streak. Needs
    /// `users.karma_reset`. Audited (`account.karma_reset`).
    async fn reset_account_karma(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<UploaderKarma> {
        let caller = caller(ctx)?;
        karma::reset(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// Change the upload standing rules for everyone (ADR 0070). Needs `standing.settings`. Every
    /// number is checked against its range (`bad_standing_settings` names the field). Audited
    /// (`standing.settings_changed`); applies at once. Stored points are never rewritten.
    async fn set_standing_settings(
        &self,
        ctx: &Context<'_>,
        input: StandingSettingsInput,
    ) -> Result<StandingSettings> {
        let caller = caller(ctx)?;
        standing::set(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Change how many emote slots channel sets start with, and what subscribed months add (ADR
    /// 0103). Needs `slots.manage`. Everyone the new numbers give more is raised, with their
    /// channel sets still at their old number; sets with a number of their own stay, and nobody
    /// loses slots. `bad_emote_slot_settings` names a field out of range. Audited
    /// (`emote_slots.settings_changed`).
    async fn set_emote_slot_settings(
        &self,
        ctx: &Context<'_>,
        input: EmoteSlotSettingsInput,
    ) -> Result<EmoteSlotChange> {
        let caller = caller(ctx)?;
        crate::emote_slots::set(state(ctx), caller, &input)
            .await
            .map_err(api_error)
    }

    /// Switch scripts off for new emote names (ADR 0071): `blocked` lists the ids of the scripts
    /// to switch off, every other one is on. At least one has to stay on (`bad_name_scripts`).
    /// Needs `names.settings`. Names already in use stay. Audited (`names.scripts_changed`);
    /// applies at once.
    async fn set_name_scripts(&self, ctx: &Context<'_>, blocked: Vec<String>) -> Result<NameRules> {
        let caller = caller(ctx)?;
        crate::name_settings::set_scripts(state(ctx), caller, &blocked)
            .await
            .map_err(api_error)
    }

    /// Turn an account's "Instant approval" on or off (ADR 0041, amendment 2). While on, its
    /// uploads are approved instantly whatever its points, and its rating is paused; turned off,
    /// the rating resumes where it was (the paused time doesn't count for decay). Needs
    /// `uploads.grant_instant`. Audited; the account is told (`account.instant_approval`).
    async fn set_instant_approval(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        enabled: bool,
    ) -> Result<cyex_tv_shared::model::InstantApprovalFlag> {
        let caller = caller(ctx)?;
        karma::set_instant(state(ctx), caller, &account_id, enabled)
            .await
            .map_err(api_error)
    }

    /// Add a reviewers' note to an emote (1 to 2000 characters). Needs `emotes.review`. Audited.
    async fn add_emote_note(
        &self,
        ctx: &Context<'_>,
        emote_id: String,
        body: String,
    ) -> Result<EmoteNote> {
        let caller = caller(ctx)?;
        moderation::add_note(state(ctx), caller, &emote_id, &body)
            .await
            .map_err(api_error)
    }

    /// Delete an emote note: its author may, and the owner. False if it was gone. Audited.
    async fn delete_emote_note(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        let caller = caller(ctx)?;
        moderation::delete_note(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Deny a pending emote's public listing, with a reason (up to 500 characters; the uploader sees
    /// it) or without one (left out, null or blank). The emote stays usable as an unlisted one
    /// (`state` is `APPROVED`), as with `reviewApprovals`. `seenName` and `seenTags` as in `approveEmote`.
    /// Needs `emotes.review`. Audited.
    async fn reject_emote(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: Option<String>,
        seen_name: Option<String>,
        seen_tags: Option<Vec<String>>,
    ) -> Result<Emote> {
        let caller = caller(ctx)?;
        let seen = Seen {
            name: seen_name.as_deref(),
            tags: seen_tags.as_deref(),
        };
        moderation::reject(state(ctx), caller, &id, reason.as_deref(), seen)
            .await
            .map_err(api_error)
    }

    /// Approve (optionally as `visibility`), reject or delete (both with an optional `reason`) up to
    /// 100 pending emotes in one step. `REJECT` denies the public listing and leaves the emote
    /// unlisted; `DELETE` removes one that breaks the rules, also from the personal-use queue: it
    /// needs `emotes.delete_any` as well, its owner is told and loses upload standing. All of it commits together, with one audit row and one notice per emote; emotes
    /// that aren't pending are left alone and listed in `failed`. `seen` (optional) says what the
    /// emotes' names and tags were when you saw them: one where they changed since is listed in
    /// `failed` too (`not_pending`). Needs `emotes.review`. `idempotencyKey` (optional UUID): a
    /// retry with it within 24 hours answers the first outcome instead of listing every emote as
    /// `not_pending`.
    #[allow(clippy::too_many_arguments)]
    async fn review_emotes(
        &self,
        ctx: &Context<'_>,
        ids: Vec<String>,
        verdict: ReviewVerdict,
        visibility: Option<EmoteVisibility>,
        reason: Option<String>,
        seen: Option<Vec<SeenEmote>>,
        idempotency_key: Option<String>,
    ) -> Result<BatchOutcome> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let request = serde_json::json!({
            "ids": ids,
            "verdict": format!("{verdict:?}"),
            "visibility": visibility.map(|v| format!("{v:?}")),
            "reason": reason,
            "seen": seen.as_ref().map(|s| format!("{s:?}")),
        });
        idempotency::once(
            state,
            caller,
            idempotency::op::REVIEW_EMOTES,
            idempotency_key.as_deref(),
            request,
            || {
                moderation::review_batch(
                    state,
                    caller,
                    &ids,
                    verdict,
                    visibility,
                    reason.as_deref(),
                    seen.as_deref(),
                )
            },
        )
        .await
        .map_err(api_error)
    }

    /// Decide the public listing, personal use or both of up to 100 emotes (ADR 0039): the main
    /// queue's Approve both, each part on its own, the personal queue and the edit dialog. The
    /// listing needs `emotes.review`, personal use `emotes.review_personal`; `reason` is
    /// optional, also for a `DENY`. With `onlyPending` (default true) a part that was already
    /// decided is skipped and an emote with nothing pending left is listed in `failed`
    /// (`not_pending`). All of it commits together, with one audit row (`emote.approved` for the
    /// first listing verdict, else `emote.approvals_changed`) and one notice per emote.
    /// Personal use is never approved for an emote wider than 3:1 (ADR 0043): asked alone it is
    /// listed in `failed` as `personal_too_wide`; with the listing decided in the same call the
    /// listing goes through and personal use is denied with that reason. `seen` as in
    /// `reviewEmotes`.
    /// `idempotencyKey` (optional UUID): a retry with it within 24 hours answers the first outcome.
    async fn review_approvals(
        &self,
        ctx: &Context<'_>,
        ids: Vec<String>,
        input: ApprovalsInput,
        seen: Option<Vec<SeenEmote>>,
        idempotency_key: Option<String>,
    ) -> Result<BatchOutcome> {
        let caller = caller(ctx)?;
        let state = state(ctx);
        let request = serde_json::json!({
            "ids": ids,
            "publicListing": input.public_listing.map(|v| format!("{v:?}")),
            "personalUse": input.personal_use.map(|v| format!("{v:?}")),
            "reason": input.reason,
            "onlyPending": input.only_pending,
            "seen": seen.as_ref().map(|s| format!("{s:?}")),
        });
        idempotency::once(
            state,
            caller,
            idempotency::op::REVIEW_APPROVALS,
            idempotency_key.as_deref(),
            request,
            || moderation::review_approvals(state, caller, &ids, &input, seen.as_deref()),
        )
        .await
        .map_err(api_error)
    }

    /// Send up to 100 pending emotes to the end of the review queue for every reviewer (an
    /// approval taken back within its undo time comes back last, ADR 0024). Emotes that aren't
    /// pending are listed in `failed`. Needs `emotes.review`. Audited (`emote.requeued`).
    async fn requeue_emotes(&self, ctx: &Context<'_>, ids: Vec<String>) -> Result<BatchOutcome> {
        let caller = caller(ctx)?;
        moderation::requeue_batch(state(ctx), caller, &ids)
            .await
            .map_err(api_error)
    }
}
