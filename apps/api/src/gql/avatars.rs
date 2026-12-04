//! GraphQL: custom profile pictures (ADR 0051). Uploading is `POST /v1/me/avatar` (multipart).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{AdminAvatar, BlockedPictures, MyAvatars};

use super::{api_error, caller, state};
use crate::avatars;

#[derive(Default)]
pub struct AvatarQuery;

#[Object]
impl AvatarQuery {
    /// Your profile pictures: the one set, the last 5 uploaded, whether the animated version
    /// shows, whether you may upload, and the upload rules.
    async fn my_avatars(&self, ctx: &Context<'_>) -> Result<MyAvatars> {
        let caller = caller(ctx)?;
        avatars::mine(state(ctx), caller).await.map_err(api_error)
    }

    /// An account's profile picture and its running stop on uploading, for staff. Needs
    /// `users.view`, `avatars.remove` or `avatars.restrict`.
    async fn account_avatar(&self, ctx: &Context<'_>, account_id: String) -> Result<AdminAvatar> {
        let caller = caller(ctx)?;
        avatars::admin(state(ctx), caller, &account_id)
            .await
            .map_err(api_error)
    }

    /// The picture files staff removed, which can't be uploaded again: newest 100 first and how
    /// many there are. Needs `avatars.remove`.
    async fn blocked_pictures(&self, ctx: &Context<'_>) -> Result<BlockedPictures> {
        let caller = caller(ctx)?;
        avatars::blocked_list(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct AvatarMutation;

#[Object]
impl AvatarMutation {
    /// Show one of your uploaded pictures (needs a subscription, `subscription_required`), or
    /// none with `id` null: your Twitch or Kick picture shows and the history is kept.
    async fn set_avatar(&self, ctx: &Context<'_>, id: Option<String>) -> Result<MyAvatars> {
        let caller = caller(ctx)?;
        avatars::set_current(state(ctx), caller, id.as_deref())
            .await
            .map_err(api_error)
    }

    /// Whether the animated version of your picture shows (else its still first frame).
    async fn set_avatar_animated(&self, ctx: &Context<'_>, animated: bool) -> Result<MyAvatars> {
        let caller = caller(ctx)?;
        avatars::set_animated(state(ctx), caller, animated)
            .await
            .map_err(api_error)
    }

    /// Delete one of your pictures from the history. The one set leaves you on your Twitch or
    /// Kick picture.
    async fn delete_avatar(&self, ctx: &Context<'_>, id: String) -> Result<MyAvatars> {
        let caller = caller(ctx)?;
        avatars::delete(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// Remove an account's profile picture (needs `avatars.remove`): it reverts to its Twitch or
    /// Kick picture, the same picture goes from every account that has it, the files are
    /// deleted and purged, the file is blocked from being uploaded again (`liftPictureBlock`
    /// undoes that), and the owner is told. False when none was set. Audited.
    async fn remove_account_avatar(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: String,
    ) -> Result<bool> {
        let caller = caller(ctx)?;
        avatars::remove(state(ctx), caller, &account_id, &reason)
            .await
            .map_err(api_error)
    }

    /// Stop an account uploading profile pictures (needs `avatars.restrict`), for good or
    /// `until` a time (RFC 3339, at most 10 years). With `removeCurrent` its current picture is
    /// removed too (needs `avatars.remove`). Replaces a running one. Audited.
    async fn restrict_avatar_uploads(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: String,
        until: Option<String>,
        remove_current: Option<bool>,
    ) -> Result<AdminAvatar> {
        let caller = caller(ctx)?;
        avatars::restrict(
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

    /// Lift an account's stop on uploading profile pictures (needs `avatars.restrict`). Audited.
    async fn lift_avatar_restriction(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        reason: Option<String>,
    ) -> Result<AdminAvatar> {
        let caller = caller(ctx)?;
        avatars::lift(state(ctx), caller, &account_id, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Lift the block on a picture file by its hash (64 hex digits): it can be uploaded again.
    /// False when it wasn't blocked. Needs `avatars.remove`. Audited.
    async fn lift_picture_block(&self, ctx: &Context<'_>, sha256: String) -> Result<bool> {
        let caller = caller(ctx)?;
        avatars::lift_block(state(ctx), caller, &sha256)
            .await
            .map_err(api_error)
    }
}
