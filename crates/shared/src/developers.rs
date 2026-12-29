//! The developer platform's API shapes: API keys (ADR 0033), channel webhooks (ADR 0034) and
//! developer apps (ADR 0083, 0100).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{AccountSummary, EventType};

/// One of your developer API keys. The key itself is shown once, when it is made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ApiKey {
    pub id: String,
    /// What you called it.
    pub name: String,
    /// The start of the key (`cyex_live_` and 8 more characters), to tell keys apart.
    pub prefix: String,
    pub created_at: String,
    /// When it last made a request, to the minute or so. `None` until it is used.
    pub last_used_at: Option<String>,
    /// Requests it made per UTC day, the last 30 days, oldest first; days without any are left
    /// out. Written every minute or so, so the last minute may be missing.
    pub usage: Vec<ApiKeyDay>,
}

/// One day of an API key's requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ApiKeyDay {
    /// The UTC day, `YYYY-MM-DD`.
    pub day: String,
    pub requests: i64,
}

/// A key just made: the key itself is in this answer only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CreatedApiKey {
    /// Send as `Authorization: Bearer <key>`. It reads public data only.
    pub key: String,
    pub api_key: ApiKey,
}

/// An API token staff made for an account (ADR 0091). It acts as the account, like your own
/// 3-day API token, and stays valid until it expires or is revoked. The token itself is shown to
/// the account's owner once, and never to staff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct IssuedToken {
    pub id: String,
    pub name: String,
    pub created_at: String,
    /// Null: it doesn't expire.
    pub expires_at: Option<String>,
    pub expired: bool,
    /// When the owner was shown the token. Null: not yet, so it can't be used yet.
    pub revealed_at: Option<String>,
    /// To the hour or so. Null until it is used.
    pub last_used_at: Option<String>,
    /// The staff member who made it; staff only, null for the owner.
    pub created_by_id: Option<String>,
}

/// A staff-made token as its owner is shown it, this once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct RevealedToken {
    /// Send as `Authorization: Bearer <token>`.
    pub token: String,
    pub token_type: String,
    pub issued_token: IssuedToken,
}

/// What staff choose for a new token (`createIssuedToken`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct IssuedTokenInput {
    /// 1 to 64 characters, so its owner knows what it is for.
    pub name: String,
    /// When it ends, such as `2027-01-31T00:00:00Z`. Left out or null: never.
    pub expires_at: Option<String>,
}

/// A channel's webhook: where its events are sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Webhook {
    pub id: String,
    pub url: String,
    /// The event types it is sent.
    #[schema(value_type = Vec<String>)]
    pub events: Vec<EventType>,
    /// Off: nothing is sent. It is turned off by hand, or after 5 deliveries in a row failed.
    pub enabled: bool,
    /// Why it is off: `manual`, `failures`, `blocked` or `editor_removed` (whoever set the URL may no
    /// longer manage the channel). `None` while it is on.
    pub disabled_reason: Option<String>,
    /// Deliveries in a row that failed after every retry.
    pub failed_deliveries: i32,
    pub created_at: String,
}

/// A webhook just made, or its secret just replaced: the secret is in this answer only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CreatedWebhook {
    /// Signs every delivery (`X-Cyex-Signature`). Keep it on your server.
    pub secret: String,
    pub webhook: Webhook,
}

/// One delivery of a webhook: what was sent and how it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct WebhookDelivery {
    pub id: String,
    /// The event's type, or `webhook.test` for Send test.
    pub event_type: String,
    /// The outbox event's ID, as the event sockets send it. `None` for a test.
    pub event_id: Option<String>,
    /// `pending`, `delivered` or `failed`.
    pub state: String,
    pub attempts: i32,
    /// The receiver's HTTP status on the last attempt, if it answered.
    pub response_status: Option<i32>,
    /// What went wrong on the last attempt.
    pub error: Option<String>,
    /// How long the last attempt took, in milliseconds.
    pub duration_ms: Option<i32>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

/// A new webhook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "CreateWebhookInput"))]
pub struct CreateWebhook {
    /// An `https://` URL on a public address.
    pub url: String,
    /// At least one of: `SET_EMOTE_ADDED`, `SET_EMOTE_REMOVED`, `SET_EMOTE_RENAMED`,
    /// `CHANNEL_ACTIVE_SET_CHANGED`, `EMOTE_UPDATED`, `COSMETIC_CREATED`, `COSMETIC_UPDATED`,
    /// `COSMETIC_DELETED`.
    #[schema(value_type = Vec<String>)]
    pub events: Vec<EventType>,
}

/// What to change on a webhook; what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "UpdateWebhookInput"))]
pub struct UpdateWebhook {
    pub url: Option<String>,
    #[schema(value_type = Option<Vec<String>>)]
    pub events: Option<Vec<EventType>>,
    /// Turning it on again starts its failure count over.
    pub enabled: Option<bool>,
}

/// An app you registered for sign-in with cyex.tv (ADR 0083).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeveloperApp {
    pub id: String,
    /// `cyex_app_` and 20 characters. Public: apps send it as `client_id`.
    pub client_id: String,
    pub name: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    /// Scope ids: `sets.emotes`, `channels.active_set`, `editors.read`, `cosmetics.select`.
    pub scopes: Vec<String>,
    pub device_sign_in: bool,
    /// The loopback redirect path, such as `/callback`; null when the loopback flow is off.
    pub redirect_path: Option<String>,
    /// Registered `https://` redirects for sign-in from a website, matched exactly. Up to 5.
    pub redirect_uris: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    /// When staff revoked it (ADR 0100): nobody can sign in with it, and it can't be changed or
    /// deleted. Null while it works.
    pub revoked_at: Option<String>,
    /// Why, when staff said.
    pub revoked_reason: Option<String>,
    /// Scopes staff took off it; you can't put them back.
    pub blocked_scopes: Vec<String>,
}

/// A developer app's settings, for `createApp` and `updateApp` (all of them each time).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct DeveloperAppInput {
    /// 2 to 40 characters.
    pub name: String,
    /// Up to 200 characters.
    pub description: Option<String>,
    /// An `https://` URL.
    pub homepage: Option<String>,
    /// Some of `sets.emotes`, `channels.active_set`, `editors.read` and `cosmetics.select`.
    pub scopes: Vec<String>,
    /// Whether people can sign in with a device code. Left out: off for a new app, as it is for
    /// one you have.
    #[serde(default)]
    pub device_sign_in: Option<bool>,
    /// Turns on the browser flow with a loopback redirect to this path, such as `/callback`.
    pub redirect_path: Option<String>,
    /// Up to 5 `https://` redirects for sign-in from a website (no IP addresses or `localhost`,
    /// no fragment). Each must later be sent exactly as registered. Left out: none.
    #[serde(default)]
    pub redirect_uris: Option<Vec<String>>,
}

/// Whether a developer app signs people in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum DeveloperAppStatus {
    Active,
    /// Its owner is blocked or deleted their account, so it signs nobody in.
    Paused,
    /// Staff revoked it.
    Revoked,
}

/// A developer app as staff see it (ADR 0100). Never a token, and never who uses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StaffDeveloperApp {
    pub id: String,
    pub client_id: String,
    pub name: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    /// Who registered it.
    pub owner: Option<AccountSummary>,
    pub status: DeveloperAppStatus,
    pub scopes: Vec<String>,
    /// Scopes staff took off; its owner can't put them back.
    pub blocked_scopes: Vec<String>,
    pub device_sign_in: bool,
    pub redirect_path: Option<String>,
    pub redirect_uris: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The last request of anyone signed in with it, to the minute or so. Null until then.
    pub last_used_at: Option<String>,
    /// People signed in with it now.
    pub users: i64,
    pub revoked_at: Option<String>,
    pub revoked_reason: Option<String>,
    /// The staff member who revoked it; null once their account is gone.
    pub revoked_by: Option<AccountSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StaffDeveloperAppPage {
    pub items: Vec<StaffDeveloperApp>,
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
}

/// Which developer apps to list; what is left out doesn't narrow.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct DeveloperAppFilter {
    /// Part of the app's name, its client ID, or its owner's name or login.
    pub search: Option<String>,
    pub status: Option<DeveloperAppStatus>,
    /// Apps that have this scope.
    pub scope: Option<String>,
    /// True: only apps staff took scopes off.
    pub limited: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum DeveloperAppSort {
    #[default]
    Newest,
    LastUsed,
    /// Most signed-in people first.
    Users,
    Name,
}

/// What a developer app is used for, in numbers (ADR 0100).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeveloperAppStats {
    /// People signed in with it now, and the sessions they have.
    pub users: i64,
    pub sessions: i64,
    /// Of the people signed in now, how many used it in the last 7 and 30 days.
    pub active_week: i64,
    pub active_month: i64,
    /// The first UTC day the counts below cover.
    pub counted_from: String,
    /// Every UTC day asked for from `countedFrom` on, oldest first. Written every minute or so,
    /// so the last minute may be missing.
    pub days: Vec<DeveloperAppDay>,
    /// One per scope the app has.
    pub scopes: Vec<DeveloperAppScopeStats>,
}

/// One UTC day of a developer app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeveloperAppDay {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub requests: i64,
    pub sign_ins: i64,
    /// Calls refused because the app doesn't have the scope for them.
    pub refused: i64,
}

/// How one scope of a developer app is used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeveloperAppScopeStats {
    pub scope: String,
    /// People signed in now who allowed it.
    pub users: i64,
    /// Calls that needed it and worked, over the days asked for.
    pub uses: i64,
}
