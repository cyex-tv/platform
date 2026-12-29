//! GraphQL: the developer platform, API keys (ADR 0033), channel webhooks (ADR 0034) and
//! developer apps (ADR 0083).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    ApiKey, CreateWebhook, CreatedApiKey, CreatedWebhook, DeveloperApp, DeveloperAppInput,
    IssuedToken, IssuedTokenInput, Platform, RevealedToken, UpdateWebhook, Webhook,
    WebhookDelivery,
};

use super::{api_error, caller, state};
use crate::{developer_apps, developers, issued_tokens, webhooks};

#[derive(Default)]
pub struct DeveloperQuery;

#[Object]
impl DeveloperQuery {
    /// Your developer API keys, oldest first, each with its requests per day for the last 30
    /// days. Never the keys themselves.
    async fn my_api_keys(&self, ctx: &Context<'_>) -> Result<Vec<ApiKey>> {
        developers::my_keys(state(ctx), caller(ctx)?)
            .await
            .map_err(api_error)
    }

    /// The API tokens staff made for you (ADR 0091), oldest first, with when each ends. Never the
    /// tokens themselves: `revealIssuedToken` shows one, once.
    async fn my_issued_tokens(&self, ctx: &Context<'_>) -> Result<Vec<IssuedToken>> {
        issued_tokens::mine(state(ctx), caller(ctx)?)
            .await
            .map_err(api_error)
    }

    /// The API tokens staff made for an account, oldest first. Never the tokens themselves. Needs
    /// `users.api_tokens` or `users.api_tokens_view`; someone else's account must not be an
    /// owner's (`owner_protected`) and must be below your highest role (`not_below_you`).
    async fn account_issued_tokens(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<IssuedToken>> {
        issued_tokens::of_account(state(ctx), caller(ctx)?, &account_id)
            .await
            .map_err(api_error)
    }

    /// The apps you registered for sign-in with cyex.tv (ADR 0083), oldest first.
    async fn my_apps(&self, ctx: &Context<'_>) -> Result<Vec<DeveloperApp>> {
        developer_apps::mine(state(ctx), caller(ctx)?)
            .await
            .map_err(api_error)
    }

    /// A channel's webhooks, for its owner and its account editors with the channel settings
    /// permission (`forbidden` for anyone else).
    async fn channel_webhooks(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
    ) -> Result<Vec<Webhook>> {
        webhooks::list(state(ctx), caller(ctx)?, platform, &id)
            .await
            .map_err(api_error)
    }

    /// A webhook's latest deliveries, newest first (the last 50 are kept).
    async fn webhook_deliveries(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<Vec<WebhookDelivery>> {
        webhooks::deliveries(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct DeveloperMutation;

#[Object]
impl DeveloperMutation {
    /// Make a developer API key: a Bearer token for bots and tools that reads public data at a
    /// higher rate than signed-out requests. The key is in this answer only. At most 10 per
    /// account (`too_many_api_keys`); made on cyex.tv only (`website_only` with a token).
    async fn create_api_key(&self, ctx: &Context<'_>, name: String) -> Result<CreatedApiKey> {
        developers::create(state(ctx), caller(ctx)?, &name)
            .await
            .map_err(api_error)
    }

    /// Revoke one of your API keys; it stops working at once. False when there was no such key.
    async fn revoke_api_key(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        developers::revoke(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Show one of the API tokens staff made for you. Only the first time: nobody can see it again
    /// or renew it (`not_found` once shown or expired). On cyex.tv only (`website_only`).
    async fn reveal_issued_token(&self, ctx: &Context<'_>, id: String) -> Result<RevealedToken> {
        issued_tokens::reveal(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Revoke an API token staff made for you; it stops working at once. False when there was no
    /// such token. On cyex.tv only (`website_only`).
    async fn revoke_issued_token(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        issued_tokens::revoke(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Make an API token for an account, next to its own 3-day token, ending when you say or
    /// never. You don't see the token: its owner is told and shows it once on cyex.tv. At most 20
    /// per account (`too_many_api_tokens`). Needs `users.api_tokens` or `users.api_tokens_create`,
    /// for the accounts `accountIssuedTokens` lists. Audited.
    async fn create_issued_token(
        &self,
        ctx: &Context<'_>,
        account_id: String,
        input: IssuedTokenInput,
    ) -> Result<IssuedToken> {
        issued_tokens::create(state(ctx), caller(ctx)?, &account_id, &input)
            .await
            .map_err(api_error)
    }

    /// Revoke an API token staff made, on the accounts `accountIssuedTokens` lists. False when it
    /// was gone already. Needs `users.api_tokens` or `users.api_tokens_revoke`. Audited.
    async fn delete_issued_token(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        issued_tokens::staff_revoke(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Register an app that people can sign in with their cyex.tv account (ADR 0083), with a
    /// device code or through the browser. At most 5 per account (`too_many_apps`); made on
    /// cyex.tv only (`website_only` with a token). Not while staff have revoked one of yours
    /// (`app_revoked`), nor with a scope they took from one (`app_scope_blocked`).
    async fn create_app(
        &self,
        ctx: &Context<'_>,
        input: DeveloperAppInput,
    ) -> Result<DeveloperApp> {
        developer_apps::create(state(ctx), caller(ctx)?, &input)
            .await
            .map_err(api_error)
    }

    /// Change one of your apps (`not_found` when it isn't yours). A scope taken off stops
    /// working for everyone signed in at once. Not an app staff revoked (`app_revoked`), nor to add
    /// a scope they took away (`app_scope_blocked`).
    async fn update_app(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: DeveloperAppInput,
    ) -> Result<DeveloperApp> {
        developer_apps::update(state(ctx), caller(ctx)?, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Delete one of your apps. Everyone signed in with it is signed out. False when there was
    /// no such app. Not one staff revoked or took scopes from (`app_revoked`, `app_limited`).
    async fn delete_app(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        developer_apps::delete(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Point a channel's events at an https URL. The secret that signs every delivery is in this
    /// answer only. At most 5 per channel (`too_many_webhooks`).
    async fn create_webhook(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
        input: CreateWebhook,
    ) -> Result<CreatedWebhook> {
        webhooks::create(state(ctx), caller(ctx)?, platform, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Change a webhook's URL or events, or turn it off or on again. One that is off because its
    /// editor may no longer manage the channel (`disabledReason` `editor_removed`) becomes the
    /// channel owner's when they turn it on; another editor has to set a new URL.
    async fn update_webhook(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: UpdateWebhook,
    ) -> Result<Webhook> {
        webhooks::update(state(ctx), caller(ctx)?, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Delete a webhook and its delivery log.
    async fn delete_webhook(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        webhooks::delete(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Replace a webhook's secret. The new one is in this answer only; the old one stops at once.
    async fn rotate_webhook_secret(&self, ctx: &Context<'_>, id: String) -> Result<CreatedWebhook> {
        webhooks::rotate_secret(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Send a `webhook.test` delivery now (once, no retries), even while the webhook is off.
    async fn test_webhook(&self, ctx: &Context<'_>, id: String) -> Result<WebhookDelivery> {
        webhooks::send_test(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }
}
