//! The GraphQL API at `/v1/gql` (ADR 0008): accounts, channels, sets and editors, emotes and the
//! review gate, roles and the audit log, search, and the `events` subscription. Uploads are REST.
//!
//! Admin and moderation fields check their permission in `catalog`, `admin` and `moderation`,
//! each naming the one it needs. Introspection stays on, so the private parts are visible in the
//! schema but closed to anyone without the permission.

use async_graphql::http::GraphiQLSource;
use async_graphql::{Context, ErrorExtensions, MergedObject, Result, Schema, SchemaBuilder};
use axum::response::Html;
use cyex_tv_auth::{AuthError, Caller};
use cyex_tv_shared::error::ApiError;

use crate::state::AppState;

mod account;
mod activity;
mod admin;
mod audit;
mod avatars;
mod bug_reports;
mod campaigns;
mod channels;
mod cosmetics;
mod deck;
mod developer_apps_staff;
mod developers;
mod editors;
mod emotes;
mod entitlements;
mod event_gift_goals;
mod events;
mod extensions;
mod imports;
mod linked_accounts;
mod moderation;
mod offline_screens;
mod persisted;
mod personal;
mod planner;
mod profile;
mod review;
mod roles;
mod search;
mod seasonal;
mod set_schedules;
mod set_themes;
mod sets;
mod shop;
mod site;
mod stats;
mod subscriber_rewards;
mod subscription;
mod user;

use extensions::{AnswerCap, AppScopes, RootFieldCap, SocketRunsSubscriptionsOnly};
pub use extensions::{
    AnswerHeld, MAX_ANSWER, MAX_ANSWERS, MAX_ARGUMENTS, MAX_BODY, MAX_BRACKETS, MAX_DEPTH,
    MAX_INTROSPECTION_DEPTH, MAX_NAME, MAX_QUERY_BYTES, MAX_ROOT_FIELDS, MAX_SELECTIONS,
    MAX_SOCKET_MESSAGE, MAX_SOCKET_SUBSCRIPTIONS, MAX_VALUES, SMALL_ANSWER, SOCKET_BURST,
    SOCKET_IDLE, SOCKET_INIT_DEADLINE, SOCKET_PING_EVERY, SocketConnection, body_limit,
    serve_socket,
};
pub use persisted::{MAX_PERSISTED, MAX_PERSISTED_BYTES, OverGet, hash_of};
pub use subscription::Subscription;
pub use user::{MeView, UserLoaders};

// The root query: one object per area, merged in the order the schema lists the fields.
#[derive(MergedObject, Default)]
pub struct Query(
    account::AccountQuery,
    user::UserQuery,
    channels::ChannelQuery,
    set_schedules::SetScheduleQuery,
    set_themes::SetThemeQuery,
    sets::SetQuery,
    emotes::EmoteQuery,
    search::SearchQuery,
    profile::ProfileQuery,
    activity::ActivityQuery,
    personal::PersonalQuery,
    events::EventQuery,
    event_gift_goals::EventGiftGoalQuery,
    imports::ImportQuery,
    editors::EditorQuery,
    cosmetics::CosmeticQuery,
    deck::DeckQuery,
    subscriber_rewards::SubscriberRewardQuery,
    campaigns::CampaignQuery,
    developers::DeveloperQuery,
    planner::PlannerQuery,
    site::SiteQuery,
    shop::ShopQuery,
    review::ReviewQuery,
    seasonal::SeasonalQuery,
    roles::AccountRoleQuery,
    audit::AuditQuery,
    moderation::ModerationQuery,
    bug_reports::BugReportQuery,
    admin::AdminQuery,
    stats::StatsQuery,
    entitlements::EntitlementQuery,
    roles::RoleQuery,
    avatars::AvatarQuery,
    offline_screens::OfflineScreenQuery,
    linked_accounts::LinkedAccountQuery,
    developer_apps_staff::StaffAppQuery,
);

// The root mutation: one object per area, merged in the order the schema lists the fields.
#[derive(MergedObject, Default)]
pub struct Mutation(
    account::AccountMutation,
    planner::PlannerMutation,
    site::SiteMutation,
    channels::ChannelMutation,
    set_schedules::SetScheduleMutation,
    set_themes::SetThemeMutation,
    sets::SetMutation,
    editors::EditorMutation,
    cosmetics::CosmeticMutation,
    deck::DeckMutation,
    subscriber_rewards::SubscriberRewardMutation,
    campaigns::CampaignMutation,
    shop::ShopMutation,
    emotes::EmoteMutation,
    review::ReviewMutation,
    seasonal::SeasonalMutation,
    moderation::ModerationMutation,
    bug_reports::BugReportMutation,
    personal::PersonalMutation,
    events::EventMutation,
    event_gift_goals::EventGiftGoalMutation,
    imports::ImportMutation,
    account::AccountSessionMutation,
    developers::DeveloperMutation,
    roles::RoleMutation,
    avatars::AvatarMutation,
    offline_screens::OfflineScreenMutation,
    linked_accounts::LinkedAccountMutation,
    developer_apps_staff::StaffAppMutation,
    admin::AdminMutation,
);

pub type ApiSchema = Schema<Query, Mutation, Subscription>;

/// Depth and complexity limits apply to every request (ADR 0008; the depth one is
/// `extensions::DepthLimit`, so schema-only introspection gets the depth tools need), and an
/// operation selects at most `MAX_ROOT_FIELDS` top-level fields and a document `MAX_SELECTIONS` in all. The public reads that fan out carry their own weight
/// (`searchEmotes` and `searchAccounts` 50, the single lookups 10), so a request can't alias
/// hundreds of them past the limit, and an answer is cut at `MAX_ANSWER`. Persisted queries
/// and the `GET` rule are in `persisted` (ADR 0035).
///
/// No "did you mean": finding it compares a wrong name with every field there is.
pub fn builder() -> SchemaBuilder<Query, Mutation, Subscription> {
    Schema::build(Query::default(), Mutation::default(), Subscription)
        .limit_complexity(1_000)
        .limit_directives(extensions::MAX_DIRECTIVES)
        .disable_suggestions()
        .extension(extensions::DepthLimit::default())
        .extension(persisted::PersistedQueries::default())
        .extension(extensions::SelectionCap)
        .extension(persisted::QueriesOnlyOverGet)
        .extension(SocketRunsSubscriptionsOnly)
        .extension(RootFieldCap)
        .extension(AnswerCap::default())
        .extension(AppScopes)
        .extension(crate::public_ids::PublicIds)
}

/// The SDL, as committed in `schema/schema.graphql`.
pub fn sdl() -> String {
    builder().finish().sdl()
}

/// `GET /v1/gql` without a query: GraphiQL against this API.
pub async fn graphiql() -> Html<String> {
    Html(
        GraphiQLSource::build()
            .endpoint("/v1/gql")
            .subscription_endpoint("/v1/gql/ws")
            .finish(),
    )
}

fn coded(code: &'static str, message: &'static str) -> async_graphql::Error {
    async_graphql::Error::new(message).extend_with(|_, e| e.set("code", code))
}

/// A limit error: its code, and the numbers as `extensions.limit` and `extensions.current`.
fn limit_error(
    code: &'static str,
    message: &'static str,
    limit: u64,
    current: u64,
) -> async_graphql::Error {
    api_error(ApiError::limit(code, message, limit, current))
}

fn internal(err: impl std::fmt::Display) -> async_graphql::Error {
    tracing::error!(error = %err, "graphql resolver failed");
    coded("internal", "Something went wrong on our end. Try again.")
}

/// An API error as a GraphQL error, keeping its code.
fn api_error(err: ApiError) -> async_graphql::Error {
    async_graphql::Error::new(err.message).extend_with(move |_, e| {
        e.set("code", err.code);
        if let Some(details) = err.details {
            e.set("limit", details.limit);
            e.set("current", details.current);
        }
    })
}

/// The client's IP as the limits saw it; empty when unknown (a test without the middleware).
fn client_ip<'a>(ctx: &Context<'a>) -> &'a str {
    ctx.data_opt::<crate::limits::ClientIp>()
        .map_or("", |ip| ip.0.as_str())
}

/// Takes one token of the heavy-reads limit for the public read being resolved.
fn heavy_read(ctx: &Context<'_>) -> Result<()> {
    crate::limits::heavy_read(state(ctx), caller_opt(ctx), client_ip(ctx)).map_err(api_error)
}

fn caller_opt<'a>(ctx: &Context<'a>) -> Option<&'a Caller> {
    ctx.data_opt::<Option<Caller>>().and_then(Option::as_ref)
}

fn auth_error(err: AuthError) -> async_graphql::Error {
    if let AuthError::Db(inner) = &err {
        return internal(inner);
    }
    async_graphql::Error::new(err.message()).extend_with(|_, e| e.set("code", err.code()))
}

fn state<'a>(ctx: &Context<'a>) -> &'a AppState {
    // `app()` puts the state into the schema; a schema without it is a wiring bug.
    ctx.data_unchecked::<AppState>()
}

/// The cookie session of an account whose deletion can still be undone (ADR 0019), when the
/// request has no live session. Only `pendingDeletion` and `restoreAccount` read it.
pub struct Restorable(pub Option<Caller>);

/// The restorable session, or `signed_out`.
fn restorable<'a>(ctx: &Context<'a>) -> Result<&'a Caller> {
    ctx.data_opt::<Restorable>()
        .and_then(|r| r.0.as_ref())
        .ok_or_else(|| {
            coded(
                "signed_out",
                "Sign in to the deleted account to restore it.",
            )
        })
}

/// The signed-in caller, or `signed_out`.
fn caller<'a>(ctx: &Context<'a>) -> Result<&'a Caller> {
    ctx.data_opt::<Option<Caller>>()
        .and_then(Option::as_ref)
        .ok_or_else(|| coded("signed_out", "Sign in to use this."))
}
