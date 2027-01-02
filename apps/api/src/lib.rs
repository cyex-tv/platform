//! The cyex.tv API (ADR 0008): GraphQL at `/v1/gql` for most things, plus a small REST part.
//! The REST router and its OpenAPI document come from the same handlers, and the GraphQL SDL from
//! the schema itself, so neither committed description can drift from the code.

// The merged GraphQL roots nest one type per area; the layout of their resolvers needs more
// than the default depth.
#![recursion_limit = "256"]

pub mod abuse;
pub mod account;
pub mod activity;
pub mod admin;
pub mod app_usage;
pub mod avatars;
pub mod bug_reports;
pub mod campaign_rules;
pub mod campaigns;
pub mod catalog;
pub mod cdn_purge;
pub mod check_gate;
pub mod check_process;
pub mod codes;
pub mod codes_key;
pub mod console_token;
pub mod cors;
pub mod cosmetics;
pub mod cursor;
pub mod deck;
pub mod deck_badges;
pub mod developer_apps;
pub mod developer_apps_staff;
pub mod developers;
pub mod direct_upload;
pub mod editors;
pub mod emote_slots;
pub mod errors;
pub mod event_gift_goals;
pub mod event_sets;
pub mod favorites;
pub mod global_sets;
pub mod gql;
pub mod idempotency;
pub mod import;
pub mod issued_tokens;
pub mod karma;
pub mod lifecycle;
pub mod limits;
pub mod linked_accounts;
pub mod looks;
pub mod merchant;
pub mod merge;
pub mod meta;
pub mod moderation;
pub mod name_settings;
pub mod offline_screens;
pub mod paging;
pub mod personal;
pub mod polar;
pub mod public_ids;
pub mod public_limits;
pub mod read_cache;
pub mod restore;
pub mod review;
pub mod routes;
pub mod search;
pub mod seasonal;
pub mod set_schedules;
pub mod shop;
pub mod short_cache;
pub mod site;
pub mod staff;
pub mod staff_messages;
pub mod standing;
pub mod state;
pub mod stats;
pub mod stripe;
pub mod subscriber_rewards;
pub mod subscription;
pub mod subscription_age;
pub mod subscription_gifts;
pub mod telemetry;
pub mod timeouts;
pub mod top_people;
pub mod transfers;
pub mod upload;
pub mod upload_memory;
pub mod views;
pub mod webhooks;

use async_graphql::http::ALL_WEBSOCKET_PROTOCOLS;
use async_graphql_axum::{GraphQLProtocol, GraphQLRequest, GraphQLResponse};
use axum::Router;
use axum::extract::{Extension, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::gql::ApiSchema;
use crate::state::{AppState, MaybeCaller};

/// Adds `components.schemas.ErrorCode`: every stable error code (`cyex_tv_shared::error_codes`),
/// as the enum of codes and, under `x-codes`, each one's group, meaning and when it happens.
struct ErrorCodes;

impl utoipa::Modify for ErrorCodes {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use cyex_tv_shared::error_codes::ERROR_CODES;
        use utoipa::openapi::extensions::ExtensionsBuilder;
        use utoipa::openapi::schema::{ObjectBuilder, Type};

        let table: Vec<serde_json::Value> = ERROR_CODES
            .iter()
            .map(|e| {
                serde_json::json!({
                    "code": e.code,
                    "group": e.group,
                    "meaning": e.meaning,
                    "when": e.when,
                })
            })
            .collect();
        let schema = ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some(
                "A stable error code, the `error` of an error answer (and `extensions.code` in                  GraphQL). Match on it; `message` is for people. Codes are never renamed or reused,                  and new ones may appear, so treat an unknown code like its HTTP status. `x-codes`                  says what each means and when it comes.",
            ))
            .enum_values(Some(ERROR_CODES.iter().map(|e| e.code)))
            .extensions(Some(ExtensionsBuilder::new().add("x-codes", table).build()))
            .build();
        openapi
            .components
            .get_or_insert_with(Default::default)
            .schemas
            .insert("ErrorCode".to_owned(), schema.into());
    }
}

#[derive(OpenApi)]
#[openapi(
    modifiers(&ErrorCodes),
    components(schemas(cyex_tv_shared::upload::UploadResult)),
    info(
        title = "cyex.tv REST API",
        description = "REST endpoints for the cyex.tv API: sign-in, uploads, and cacheable reads for chat clients. Everything else is served via GraphQL at /v1/gql.",
        license(name = "AGPL-3.0-only")
    ),
    servers((url = "https://api.cyex.tv", description = "Production")),
    tags(
        (name = "system", description = "Health checks."),
        (name = "auth", description = "Sign-in with Twitch, Kick or Discord, and app sign-in: the authorization code with PKCE and a loopback redirect (ADR 0021), or a device code (RFC 8628), for cyex deck and the apps developers register (ADR 0083)."),
        (name = "emotes", description = "Emote uploads."),
        (name = "cosmetics", description = "cyex.tv chat badges and name paints (ADR 0015): the catalog, chatters' picks, and staff picture uploads."),
        (name = "deck", description = "cyex deck badges (ADR 0101): the catalog, and who shows which. Sold and picked on cyex.app, documented at https://cyex.app/deck/docs/."),
        (name = "avatars", description = "Custom profile pictures for subscribers (ADR 0051): the upload, and chatters' pictures for chat clients."),
        (name = "offline-screens", description = "Animated offline screens for subscribers (ADR 0093): the upload, and the screen a channel shows while offline, for chat clients."),
        (name = "visits", description = "The website's anonymous daily visitor count (ADR 0072): no cookies, only daily totals are kept."),
        (name = "shop", description = "Shop payment webhook. Manage items, checkout, orders and codes through GraphQL."),
        (name = "reads", description = "Public, cacheable reads for chat clients. Every response includes `RateLimit-Limit`, `RateLimit-Remaining`, and `RateLimit-Reset` (seconds until the allowance is full again); `429` responses also include `Retry-After`. Bots can send a developer API key via `Authorization: Bearer cyex_live_...` (created on your cyex.tv profile, ADR 0033) to read the same data under a separate limit, which the headers then describe.")
    )
)]
pub struct ApiDoc;

/// The REST routes, with their OpenAPI description attached.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(routes::system::router())
        .merge(routes::v1::router())
        .merge(routes::uploads::router())
        .merge(routes::offline_screens::router())
        .merge(routes::app_auth::router())
        .merge(routes::visits::router())
}

/// The service, ready to serve: REST, GraphQL (`POST /v1/gql`, GraphiQL on `GET`) and GraphQL
/// subscriptions (`/v1/gql/ws`).
pub fn app(state: AppState) -> Router {
    let schema = gql::builder()
        .data(state.clone())
        .data(gql::UserLoaders::new(state.clone()))
        .finish();
    let (rest_router, _spec) = router().split_for_parts();
    rest_router
        .merge(routes::sampling::router())
        .route(
            "/v1/gql",
            get(graphql_get).post(axum::handler::Handler::layer(
                graphql,
                axum::middleware::from_fn(gql::body_limit),
            )),
        )
        .route("/v1/gql/ws", get(graphql_ws))
        .layer(Extension(schema))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            upload_memory::middleware,
        ))
        // Inside the limits, CORS and version headers, so a 504 carries them too.
        .layer(axum::middleware::from_fn(timeouts::middleware))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            limits::middleware,
        ))
        // Outside the limits: preflights aren't counted, and a 429 still carries CORS headers.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            cors::middleware,
        ))
        // Outside the limits and CORS: the version header (and the deprecation headers) go on
        // 429s too.
        .layer(axum::middleware::from_fn(meta::middleware))
        // Around the limits and CORS, so 429s and refused preflights are counted too. Requests
        // for no route at all are not.
        .route_layer(axum::middleware::from_fn_with_state(
            state.metrics.clone(),
            cyex_tv_shared::metrics::track,
        ))
        // The statistics page's load numbers (ADR 0072): counted in memory, same scope.
        .route_layer(axum::middleware::from_fn_with_state(
            state.telemetry.clone(),
            telemetry::track,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// The api's scrape-time gauges: live-update subscribers and the database pool.
pub async fn scrape_gauges(state: &AppState) -> String {
    use cyex_tv_shared::metrics::gauge;
    let mut out = String::new();
    let (subscribers, topics) = state.hub.stats();
    gauge(
        &mut out,
        "cyex_tv_hub_subscribers",
        "GraphQL subscriptions connected.",
        &[(vec![], subscribers as f64)],
    );
    gauge(
        &mut out,
        "cyex_tv_hub_topics",
        "Topics watched by at least one subscriber.",
        &[(vec![], topics as f64)],
    );
    pool_gauges(&mut out, &state.db);
    out
}

/// Pool size and idle connections.
fn pool_gauges(out: &mut String, db: &sqlx::PgPool) {
    use cyex_tv_shared::metrics::gauge;
    gauge(
        out,
        "cyex_tv_db_pool_connections",
        "Database connections open.",
        &[(vec![], f64::from(db.size()))],
    );
    gauge(
        out,
        "cyex_tv_db_pool_idle",
        "Database connections idle.",
        &[(vec![], db.num_idle() as f64)],
    );
}

/// `POST /v1/gql`, run as the caller. A cookie caller must send the site's `Origin`, since every
/// POST counts as a write (`bad_origin` otherwise).
// Each argument is an axum extractor; grouping them would only hide what the handler reads.
#[allow(clippy::too_many_arguments)]
async fn graphql(
    State(state): State<AppState>,
    Extension(schema): Extension<ApiSchema>,
    ip: Option<Extension<limits::ClientIp>>,
    key: Option<Extension<developers::KeyUse>>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
    MaybeCaller(caller): MaybeCaller,
    request: GraphQLRequest,
) -> axum::response::Response {
    // Without a live session, the cookie may still belong to an account whose deletion can be
    // undone (ADR 0019): `pendingDeletion` and `restoreAccount` use it, nothing else does.
    let restorable = match &caller {
        Some(_) => None,
        None => match state
            .auth
            .restorable_caller(&state.db, &method, &headers)
            .await
        {
            Ok(found) => found,
            Err(err) => return cyex_tv_shared::error::ApiError::from(err).into_response(),
        },
    };
    // A signed-in caller counts under the per-account limit, which is the one the
    // `RateLimit-*` headers describe (over the per-IP one the middleware sets).
    let mut quota = None;
    if let Some(caller) = &caller {
        match limits::take_quota(
            &state.limits,
            limits::AccountLimit::GqlAccount,
            &caller.quota_key(),
            caller.account_id,
        ) {
            Ok(q) => quota = Some(q),
            Err((wait, q)) => return limits::too_many_quota(wait, q),
        }
    }
    let ip = ip.map_or_else(|| limits::ClientIp(String::new()), |Extension(ip)| ip);
    let held = gql::AnswerHeld::default();
    let response: GraphQLResponse = schema
        .execute(
            request
                .into_inner()
                .data(caller)
                .data(gql::Restorable(restorable))
                .data(key.map(|Extension(k)| k))
                .data(ip.clone())
                .data(held.clone()),
        )
        .await
        .into();
    let mut response = response.into_response();
    if let Some(q) = quota {
        limits::set_quota(response.headers_mut(), q);
    }
    send_answer(&state, &ip, held, response)
}

/// Sends a GraphQL answer. What it takes in memory counts until it is sent ([`gql::AnswerHeld`]),
/// and one address may have only so many large ones on their way (`busy`).
fn send_answer(
    state: &AppState,
    ip: &limits::ClientIp,
    held: gql::AnswerHeld,
    response: axum::response::Response,
) -> axum::response::Response {
    let place = if held.size() > gql::SMALL_ANSWER {
        match state.limits.answers.try_take(&ip.0) {
            Some(place) => Some(place),
            None => {
                return cyex_tv_shared::error::ApiError::new(
                    axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    "busy",
                    "Several large answers are on their way to you. Read them first.",
                )
                .into_response();
            }
        }
    } else {
        None
    };
    held.until_sent(response, place)
}

/// How long a shared cache may keep a public GraphQL answer over `GET` (as the REST reads).
pub const GQL_GET_MAX_AGE: u32 = 30;

/// A `GET /v1/gql` request as async-graphql takes it: `query`, `operationName` (or
/// `operation_name`), and `variables` and `extensions` as JSON text.
fn get_request(
    params: &std::collections::HashMap<String, String>,
) -> Result<async_graphql::Request, &'static str> {
    let mut request = async_graphql::Request::new(params.get("query").cloned().unwrap_or_default());
    if let Some(name) = params
        .get("operationName")
        .or_else(|| params.get("operation_name"))
        .filter(|n| !n.is_empty())
    {
        request = request.operation_name(name.clone());
    }
    if let Some(raw) = params.get("variables").filter(|v| !v.is_empty()) {
        let json: serde_json::Value =
            serde_json::from_str(raw).map_err(|_| "`variables` isn't JSON.")?;
        request = request.variables(async_graphql::Variables::from_json(json));
    }
    if let Some(raw) = params.get("extensions").filter(|v| !v.is_empty()) {
        let map: std::collections::HashMap<String, async_graphql::Value> =
            serde_json::from_str(raw).map_err(|_| "`extensions` isn't a JSON object.")?;
        request.extensions = async_graphql::Extensions(map);
    }
    Ok(request)
}

fn bad_get(message: &'static str) -> axum::response::Response {
    use axum::http::StatusCode;
    let body = serde_json::json!({
        "data": null,
        "errors": [{ "message": message, "extensions": { "code": "bad_request" } }],
    });
    let mut response = (StatusCode::BAD_REQUEST, axum::Json(body)).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// `GET /v1/gql` (ADR 0035): GraphiQL without a query; otherwise a query (never a mutation,
/// `post_required`), by its text or as a persisted query. The session cookie is never read here,
/// so no other site can make a signed-in browser run anything; a Bearer token is (an app or a
/// console token). Public answers are cacheable (`public, max-age=30`, `ETag`, `304`), signed-in
/// and failed ones are not, and `Vary: Authorization` keeps them apart.
async fn graphql_get(
    State(state): State<AppState>,
    Extension(schema): Extension<ApiSchema>,
    ip: Option<Extension<limits::ClientIp>>,
    key: Option<Extension<developers::KeyUse>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::http::header::{
        ALLOW, CACHE_CONTROL, CONTENT_TYPE, COOKIE, ETAG, IF_NONE_MATCH, VARY,
    };
    use axum::http::{HeaderValue, StatusCode};

    if !params.contains_key("query") && !params.contains_key("extensions") {
        return gql::graphiql().await.into_response();
    }
    let request = match get_request(&params) {
        Ok(request) => request,
        Err(message) => return bad_get(message),
    };
    // Bearer only: without the cookie, a cross-site `GET` runs signed out.
    let mut bare = headers.clone();
    bare.remove(COOKIE);
    let caller = match state
        .auth
        .caller(&state.db, &axum::http::Method::GET, &bare)
        .await
    {
        Ok(caller) => caller,
        Err(err) => return cyex_tv_shared::error::ApiError::from(err).into_response(),
    };
    let client = ip.as_ref().map(|Extension(ip)| ip);
    let caller = match linked_accounts::admit(&state, caller, client, &headers).await {
        Ok(caller) => caller,
        Err(err) => return err.into_response(),
    };
    state.app_usage.request(caller.as_ref());
    let mut quota = None;
    if let Some(caller) = &caller {
        state.limits.load(&state.db, caller.account_id).await;
        match limits::take_quota(
            &state.limits,
            limits::AccountLimit::GqlAccount,
            &caller.quota_key(),
            caller.account_id,
        ) {
            Ok(q) => quota = Some(q),
            Err((wait, q)) => return limits::too_many_quota(wait, q),
        }
    }
    let signed_in = caller.is_some();
    let ip = ip.map_or_else(|| limits::ClientIp(String::new()), |Extension(ip)| ip);
    let held = gql::AnswerHeld::default();
    let answer = schema
        .execute(
            request
                .data(caller)
                .data(gql::Restorable(None))
                .data(ip.clone())
                .data(key.map(|Extension(key)| key))
                .data(held.clone())
                .data(gql::OverGet),
        )
        .await;
    let refused = answer.errors.iter().any(|e| {
        e.extensions
            .as_ref()
            .and_then(|x| x.get("code"))
            .is_some_and(|c| *c == async_graphql::Value::from("post_required"))
    });
    let failed = !answer.errors.is_empty();
    let Ok(json) = serde_json::to_vec(&answer) else {
        return cyex_tv_shared::error::ApiError::internal().into_response();
    };
    let etag = {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(&json);
        let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!("\"{hex}\"")
    };
    let cache = if refused || failed {
        "no-store".to_owned()
    } else if signed_in {
        "private, no-cache".to_owned()
    } else {
        format!("public, max-age={GQL_GET_MAX_AGE}, stale-while-revalidate=60, stale-if-error=600")
    };
    let fresh = !failed
        && headers
            .get(IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(',')
                    .map(str::trim)
                    .any(|t| t == etag || t.strip_prefix("W/") == Some(etag.as_str()))
            });
    let mut response = if refused {
        (
            StatusCode::METHOD_NOT_ALLOWED,
            [(CONTENT_TYPE, "application/json")],
            json,
        )
            .into_response()
    } else if fresh {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(CONTENT_TYPE, "application/json")], json).into_response()
    };
    let out = response.headers_mut();
    if refused {
        out.insert(ALLOW, HeaderValue::from_static("POST"));
    }
    if !failed && let Ok(v) = HeaderValue::from_str(&etag) {
        out.insert(ETAG, v);
    }
    if let Ok(v) = HeaderValue::from_str(&cache) {
        out.insert(CACHE_CONTROL, v);
    }
    out.append(VARY, HeaderValue::from_static("authorization"));
    if let Some(q) = quota {
        limits::set_quota(out, q);
    }
    send_answer(&state, &ip, held, response)
}

/// `/v1/gql/ws` (`graphql-transport-ws`, or the older `graphql-ws`): subscriptions only, at most
/// `gql::MAX_SOCKET_SUBSCRIPTIONS` at once. No caller is attached, so nothing on the socket runs
/// as a signed-in account. Messages are at most `gql::MAX_SOCKET_MESSAGE`, `connection_init` must
/// come within `gql::SOCKET_INIT_DEADLINE`, a socket silent for `gql::SOCKET_IDLE` is closed,
/// and one IP holds at most `Rates::sockets_per_ip` open at once (429 past that).
async fn graphql_ws(
    State(state): State<AppState>,
    Extension(schema): Extension<ApiSchema>,
    ip: Option<Extension<limits::ClientIp>>,
    protocol: GraphQLProtocol,
    upgrade: WebSocketUpgrade,
) -> axum::response::Response {
    let ip = ip.map_or_else(String::new, |Extension(ip)| ip.0);
    let Some(slot) = state.limits.sockets.try_take(&ip) else {
        tracing::info!(%ip, "too many open sockets");
        return limits::too_many_open();
    };
    upgrade
        .protocols(ALL_WEBSOCKET_PROTOCOLS)
        .read_buffer_size(16 * 1024)
        .max_message_size(gql::MAX_SOCKET_MESSAGE)
        .max_frame_size(gql::MAX_SOCKET_MESSAGE)
        .on_upgrade(move |stream| async move {
            let counted = move || state.limits.gql.check(&ip).is_ok();
            gql::serve_socket(stream, schema, protocol, counted).await;
            drop(slot);
        })
}

/// The OpenAPI document, as committed in `openapi/openapi.json`.
pub fn openapi() -> utoipa::openapi::OpenApi {
    router().split_for_parts().1
}
