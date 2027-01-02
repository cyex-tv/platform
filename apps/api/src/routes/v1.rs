//! The REST part of v1 (ADR 0008). Everything else is GraphQL at `/v1/gql`. REST covers only:
//! - sign-in redirects;
//! - the upload (transcoding is the worker's);
//! - the small, cacheable reads chat clients poll;
//! - the payment providers' webhooks for the shop (ADR 0049, 0104), which need the raw body for
//!   its signature.
//!
//! The others answer `501 not_implemented` until their phase builds them.

use axum::Json;
use axum::extract::multipart::Field;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_TYPE, ETAG, IF_NONE_MATCH, LINK,
    LOCATION, SET_COOKIE, VARY,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use cyex_tv_auth::cookies;
use cyex_tv_auth::flow::Callback;
use cyex_tv_auth::{AuthError, Via};
use cyex_tv_media::config::MediaKind;
use cyex_tv_shared::error::{ApiError, ApiResult, ErrorBody};
use cyex_tv_shared::model::{
    CallbackQuery, Channel, ChannelsLookup, ChannelsLookupResult, ConsoleToken, CosmeticCatalog,
    CosmeticCount, CosmeticCounts, CosmeticKind, DeckBadgeCatalog, Emote, EmoteSet,
    EmoteVisibility, EventHolderEntry, LoginQuery, PersonalLookup, PersonalLookupResult,
    PersonalSetEntry, Platform, PublicLimits, SetChanges, SetEmotePage, SetEmotesQuery, SetQuery,
    SetsLookup, SetsLookupResult, UploadCosmeticImage, UploadEmote, UserByConnection,
    UserCosmeticsQuery, UserCosmeticsResult, UserDeckBadgesQuery, UserDeckBadgesResult,
    UsersLookup, UsersLookupResult,
};
use cyex_tv_shared::model::{MyAvatars, UploadAvatar, UserAvatarsResult};
use cyex_tv_shared::upload::{CosmeticImageUploaded, EmoteUploaded, LimitsUsed};
use futures_util::stream;
use serde::Serialize;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::catalog::Reader;
use crate::read_cache::{self, Body};
use crate::state::{AppState, MaybeCaller};
use crate::views::OpenSet;
use crate::{avatars, catalog, cosmetics, deck_badges, moderation, shop, upload};

/// What the body of an upload may be for a file of `file` bytes: room for the other fields, and for
/// the part of a file that is over its limit, so it is refused as `too_large` with its numbers.
/// Anything beyond is never read.
fn upload_body_limit(file: usize) -> DefaultBodyLimit {
    DefaultBodyLimit::max(file + 1024 * 1024)
}

/// The providers' notifications are a few KB; anything over 64 KB is refused before it is read.
const WEBHOOK_BODY_LIMIT: usize = 64 * 1024;
/// Stripe's events hold whole objects (an invoice with its lines).
const STRIPE_BODY_LIMIT: usize = 256 * 1024;

pub fn router() -> OpenApiRouter<AppState> {
    // Each upload's body is cut at its own file limit: a badge may be larger than what everyone
    // may send.
    let emote = OpenApiRouter::new()
        .routes(routes!(upload_emote))
        .layer(upload_body_limit(cyex_tv_media::EmoteRules::MAX_BYTES));
    let cosmetic = OpenApiRouter::new()
        .routes(routes!(upload_cosmetic_image))
        .layer(upload_body_limit(
            cyex_tv_media::config::MediaConfig::current().max_upload_bytes(),
        ));
    let avatar = OpenApiRouter::new()
        .routes(routes!(upload_avatar))
        .layer(upload_body_limit(
            cyex_tv_media::AvatarRules::limits().max_bytes,
        ));
    let webhook = OpenApiRouter::new()
        .routes(routes!(polar_webhook))
        .layer(DefaultBodyLimit::max(WEBHOOK_BODY_LIMIT));
    let stripe = OpenApiRouter::new()
        .routes(routes!(stripe_webhook))
        .layer(DefaultBodyLimit::max(STRIPE_BODY_LIMIT));
    OpenApiRouter::new()
        .merge(emote)
        .merge(cosmetic)
        .merge(avatar)
        .merge(webhook)
        .merge(stripe)
        .routes(routes!(login))
        .routes(routes!(callback))
        .routes(routes!(logout))
        .routes(routes!(export_token))
        .routes(routes!(get_channel))
        .routes(routes!(get_set))
        .routes(routes!(lookup_sets))
        .routes(routes!(lookup_channels))
        .routes(routes!(get_user))
        .routes(routes!(lookup_users))
        .routes(routes!(get_set_emotes))
        .routes(routes!(get_global_set))
        .routes(routes!(get_limits))
        .routes(routes!(get_emote))
        .routes(routes!(lookup_personal_sets))
        .routes(routes!(get_event))
        .routes(routes!(get_cosmetics))
        .routes(routes!(get_cosmetic_counts))
        .routes(routes!(get_cosmetic_count))
        .routes(routes!(get_subscription_age))
        .routes(routes!(get_user_cosmetics))
        .routes(routes!(get_user_avatars))
        .routes(routes!(get_deck_badges))
        .routes(routes!(get_user_deck_badges))
}

// Auth

pub(crate) fn platform(raw: &str) -> ApiResult<Platform> {
    raw.parse()
        .map_err(|_| ApiError::from(AuthError::UnknownPlatform))
}

/// A `302 Found` that sets cookies and is never cached.
fn found(location: &str, cookies: &[String]) -> ApiResult<Response> {
    let mut response = StatusCode::FOUND.into_response();
    let headers = response.headers_mut();
    headers.insert(
        LOCATION,
        HeaderValue::from_str(location).map_err(|_| ApiError::internal())?,
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for cookie in cookies {
        headers.append(
            SET_COOKIE,
            HeaderValue::from_str(cookie).map_err(|_| ApiError::internal())?,
        );
    }
    Ok(response)
}

/// Start signing in with Twitch, Kick or Discord.
///
/// Redirects to the platform's consent page and sets a short-lived cookie holding `state`. With
/// `link=true` and a signed-in session, the identity is linked to the current account instead.
#[utoipa::path(
    get,
    path = "/v1/auth/{platform}/login",
    tag = "auth",
    params(("platform" = Platform, Path, description = "`twitch`, `kick` or `discord` (sign-in only; Discord has no channel)."), LoginQuery),
    responses(
        (status = 302, description = "Redirect to the platform's sign-in page."),
        (status = 400, description = "`unknown_platform` or `bad_return_to`.", body = ErrorBody),
        (status = 401, description = "`signed_out`: `link=true` without a session.", body = ErrorBody),
        (status = 403, description = "`bad_origin`: `link=true` opened from another site.", body = ErrorBody),
        (status = 503, description = "`unavailable`: sign-in with this platform isn't set up.", body = ErrorBody)
    )
)]
async fn login(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    Query(query): Query<LoginQuery>,
    headers: HeaderMap,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Response> {
    let platform = platform(&raw)?;
    // Linking changes the account, so it only starts from cyex.tv, never from another site's link.
    if query.link.unwrap_or(false)
        && headers
            .get("sec-fetch-site")
            .is_some_and(|site| site == "cross-site")
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "bad_origin",
            "Link a platform from your account page on cyex.tv.",
        ));
    }
    // Another site's link must not swap the account someone is signed in with either.
    if caller.as_ref().is_some_and(|c| c.via == Via::Cookie)
        && headers
            .get("sec-fetch-site")
            .is_some_and(|site| site == "cross-site")
    {
        return found(state.auth.config().site_url.as_str(), &[]);
    }
    let started = state
        .auth
        .start(
            &state.db,
            platform,
            query.return_to.as_deref(),
            query.link.unwrap_or(false),
            caller.as_ref(),
        )
        .await?;
    found(&started.location, &[started.set_cookie])
}

/// Whether the request is a browser opening a page.
fn wants_page(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"))
}

/// The sign-in page, told that the account is restricted and until when.
fn blocked_page(site: &str, until: Option<chrono::DateTime<chrono::Utc>>) -> String {
    let until = until.map_or_else(
        || "indefinite".to_owned(),
        |t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    );
    format!("{site}/signin?restricted={until}")
}

/// Where the platform sends the browser back to.
///
/// Checks `state` against the cookie set at login, signs in (or links), sets the session cookie
/// and redirects to `return_to`.
#[utoipa::path(
    get,
    path = "/v1/auth/{platform}/callback",
    tag = "auth",
    params(("platform" = Platform, Path, description = "`twitch`, `kick` or `discord` (sign-in only; Discord has no channel)."), CallbackQuery),
    responses(
        (status = 302, description = "Signed in. Redirects to `return_to`. A browser (`Accept: text/html`) whose account is blocked goes to the sign-in page instead, which says until when."),
        (status = 400, description = "`bad_state` (bad, expired or used `state`) or `declined` (the user canceled).", body = ErrorBody),
        (status = 403, description = "`account_deleted`, `account_blocked` or `ip_restricted`.", body = ErrorBody),
        (status = 409, description = "`identity_taken`: linked to another account; `platform_already_linked`.", body = ErrorBody),
        (status = 502, description = "`platform_error`: the platform didn't answer as expected.", body = ErrorBody)
    )
)]
async fn callback(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    Query(query): Query<CallbackQuery>,
    ip: Option<axum::Extension<crate::limits::ClientIp>>,
    headers: HeaderMap,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Response> {
    let platform = platform(&raw)?;
    let cookie_state = cookies::read(&headers, cookies::STATE);
    let browser = cookies::read(&headers, cookies::BROWSER);
    let address = ip.and_then(|ip| cyex_tv_shared::ratelimit::public_network(&ip.0.0));
    let finished = state
        .auth
        .finish(
            &state.db,
            platform,
            &Callback {
                code: query.code.as_deref(),
                state: query.state.as_deref(),
                error: query.error.as_deref(),
                user_agent: headers
                    .get(axum::http::header::USER_AGENT)
                    .and_then(|v| v.to_str().ok()),
                address: address.as_deref(),
                browser: browser.as_deref(),
            },
            cookie_state.as_deref(),
            caller.as_ref(),
        )
        .await;
    let finished = match finished {
        Ok(finished) => finished,
        // A person in a browser reads on the sign-in page until when; only the one who just proved
        // the login is theirs gets here.
        Err(cyex_tv_auth::AuthError::AccountBlocked(until)) if wants_page(&headers) => {
            return found(
                &blocked_page(&state.auth.config().site_origin(), until),
                &[],
            );
        }
        Err(err) => return Err(err.into()),
    };
    tracing::info!(
        account = %cyex_tv_db::ids::to_text(finished.account_id),
        %platform,
        created = finished.created,
        linked = finished.linked,
        "signed in"
    );
    // Campaign trigger rules on `account.created` and `account.linked` (ADR 0060).
    crate::campaign_rules::after_sign_in(
        &state,
        finished.account_id,
        &platform.to_string(),
        finished.created,
        finished.linked,
    )
    .await;
    found(&finished.location, &finished.set_cookies)
}

/// Sign out and end the session.
///
/// With the cookie, the request must come from `https://cyex.tv` (`Origin`).
#[utoipa::path(
    post,
    path = "/v1/auth/logout",
    tag = "auth",
    responses(
        (status = 204, description = "Signed out. The session cookie is cleared."),
        (status = 403, description = "`bad_origin`: the cookie was sent from another site.", body = ErrorBody)
    )
)]
async fn logout(
    State(state): State<AppState>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Response> {
    // A session signed in only to restore a deleted account (ADR 0019) ends too.
    let caller = match caller {
        Some(c) => Some(c),
        None => {
            state
                .auth
                .restorable_caller(&state.db, &method, &headers)
                .await?
        }
    };
    let clear = state.auth.sign_out(&state.db, caller.as_ref()).await?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_str(&clear).map_err(|_| ApiError::internal())?,
    );
    Ok(response)
}

/// Make a personal API token (a console token).
///
/// A Bearer token that acts as you, for a GraphQL playground, a script or moving things between
/// your accounts (ADR 0028). Send it as `Authorization: Bearer <token>` to `/v1/gql` and the REST
/// calls. It has your account's own rights (your roles count; owner-only and website-only actions
/// such as deleting the account don't work with it) and lasts 3 days. Only one at a time: making
/// a new one signs the last one out. It shows as `Console token` under your sessions, where you
/// can sign it out; signing out any session, or everywhere, ends it too (ADR 0029). The token is
/// in this answer only.
///
/// The website's cookie only, from `https://cyex.tv` (`Origin`); a Bearer token can't make one.
/// 5 an hour. On cyex.tv, run `copy(await cyextv.token())` in the browser console.
#[utoipa::path(
    post,
    path = "/v1/auth/token/export",
    tag = "auth",
    responses(
        (status = 200, description = "New token. Never cached.", body = ConsoleToken),
        (status = 401, description = "`signed_out`: no website session.", body = ErrorBody),
        (status = 403, description = "`bad_origin`: the cookie was sent from another site, or `website_only`: sent with a Bearer token.", body = ErrorBody),
        (status = 429, description = "`rate_limited`.", body = ErrorBody)
    )
)]
async fn export_token(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Response> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    let user_agent = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let token = crate::console_token::mint(&state, &caller, user_agent).await?;
    let mut response = Json(token).into_response();
    let h = response.headers_mut();
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        axum::http::header::PRAGMA,
        HeaderValue::from_static("no-cache"),
    );
    Ok(response)
}

// Upload

/// App sign-in sessions (ADR 0021) can't upload: no scope covers it.
pub(crate) fn no_app_scope(caller: &cyex_tv_auth::Caller) -> ApiResult<()> {
    match caller.app_client {
        Some(_) => Err(crate::errors::insufficient_scope()),
        None => Ok(()),
    }
}

/// A text form field, read chunk by chunk and refused (`bad_form`) as soon as it passes `max`
/// bytes, so a long field is never held whole.
async fn capped_text(field: &mut Field<'_>, max: usize) -> ApiResult<String> {
    let bad_form = |message: &str| ApiError::new(StatusCode::BAD_REQUEST, "bad_form", message);
    let mut bytes = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|_| bad_form("A form field couldn't be read."))?
    {
        if bytes.len() + chunk.len() > max {
            return Err(bad_form("A form field is too long."));
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| bad_form("A form field couldn't be read."))
}

/// Upload an emote. It starts `pending`: usable in your own sets, hidden from everyone else until a
/// moderator approves it. Manage it afterwards through GraphQL.
///
/// PNG, APNG, GIF, WebP, AVIF (still or animated) or JPEG; at most 8 MB, 1000×1000 px and 1000
/// frames. Sign in first (with the cookie, from `https://cyex.tv`). At most 20 uploads an hour.
/// An emote is public unless the form makes it private. The flags `zero_width` and `private` may
/// be set at once (each `true` or `false`, default `false`), and `visibility` (`public` or
/// `private`; with `private` too, they must agree; `unlisted` is for staff with `emotes.flags`,
/// `bad_visibility` for anyone else); `updateEmote` changes them later. NSFW emotes aren't
/// allowed: `nsfw=true` is `nsfw_not_allowed` (`nsfw=false` is still taken). `owner_id` uploads for an account you edit
/// with `EMOTE_UPLOAD` (ADR 0014): it owns the emote, and the upload counts against both of you.
/// `keep_unlisted=true` (only when the owner has instant approval, ADR 0041 amendment 2) skips
/// asking for a public listing: the emote is usable at once, stays unlisted and out of review,
/// and no listing verdict on it moves the owner's karma (a removal by staff still costs);
/// `requestEmoteListing` asks later.
/// `seasonal_season` (a season's key) with `seasonal_original` (an emote ID) uploads a seasonal
/// version of that emote (ADR 0063): both are checked before the file is decoded, the link waits
/// for its own review, and the upload never gets instant approval.
/// `upload_anyway=true` (as `zero_width`) goes ahead although the picture looks like an existing
/// emote (`looks_like_existing`); the same file or pixels as someone else's emote is
/// `duplicate_emote` and stays refused.
#[utoipa::path(
    post,
    path = "/v1/emotes",
    tag = "emotes",
    request_body(content = UploadEmote, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Accepted. Files are processing and the emote is `pending`. `id`, `state`, `files`, and `limits_used` match the `POST /v1/cosmetics/images` response (`UploadResult`).", body = EmoteUploaded),
        (status = 400, description = "`bad_form`, or for emotes `bad_name`, `bad_tag`, `too_many_tags` (with `details`), `bad_visibility` (`unlisted` without `emotes.flags`), `nsfw_not_allowed`, `bad_seasonal_upload` (also when `seasonal_original` names no emote you can see) or `unknown_season`; for pictures `bad_kind` (kind is badge or paint).", body = ErrorBody),
        (status = 401, description = "`signed_out`.", body = ErrorBody),
        (status = 403, description = "`restricted` (you or the owner you upload for), `keep_unlisted_not_allowed` (`keep_unlisted` without instant approval, ADR 0041), `forbidden` (no `EMOTE_UPLOAD` there, or no `cosmetics.manage` for a picture), `account_too_new` or `not_in_good_standing` (a seasonal version), or `bad_origin` for a cookie from another site.", body = ErrorBody),
        (status = 409, description = "`duplicate_emote`: the picture is the same file or the same pixels as an emote someone else has (not yours, not in the seasonal original's family); `matches` names it when it is listed. `looks_like_existing`: at least 90% alike (at most 6 of 64 dHash bits differ) to such an emote; `matches` has up to 3, closest first, each with `similarity` (0 to 100). Nothing was stored: send the same form again with `upload_anyway=true` to upload anyway (it never overrides `duplicate_emote`). `too_many_pending` (emotes only): the owner already has as many emotes waiting for review as it may (20 unless its roles say otherwise; `uploadQuota`). `details` has `limit` and `current`. For a seasonal version also `too_many_seasonal_links`, `version_same_file` or `version_in_family`.", body = ErrorBody),
        (status = 413, description = "`too_large`: over the byte cap (8 MB), or the side or frame cap. For bytes, `details` has the cap and the size sent.", body = ErrorBody),
        (status = 415, description = "`unsupported_format`: not PNG, APNG, GIF, WebP, JPEG or AVIF.", body = ErrorBody),
        (status = 422, description = "`invalid_image` (doesn't decode), `blocked`, or for pictures `bad_dimensions`.", body = ErrorBody),
        (status = 429, description = "`rate_limited`: the uploads an hour (20 unless the account's roles say otherwise), three times as many files sent, more than 4 at once, or the per-IP limit.", body = ErrorBody),
        (status = 503, description = "`unavailable`: storage isn't reachable. `busy`: many uploads are on their way; send it again after `Retry-After`.", body = ErrorBody)
    )
)]
async fn upload_emote(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    ip: Option<axum::Extension<crate::limits::ClientIp>>,
    headers: HeaderMap,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    no_app_scope(&caller)?;
    crate::linked_accounts::may_upload(&caller)?;
    let _place = upload::begin(&state, &caller).await?;
    // The emote rules are fixed for everyone (`EmoteRules`); the size is checked as the file
    // streams in.
    let emote_limits = cyex_tv_media::Limits::emote();
    let bad_form = |message: &str| ApiError::new(StatusCode::BAD_REQUEST, "bad_form", message);
    let mut name = None;
    let mut tags = None;
    let mut flags = upload::Flags::default();
    let mut private: Option<bool> = None;
    let mut visibility: Option<EmoteVisibility> = None;
    let mut owner_id: Option<String> = None;
    let mut seasonal_season: Option<String> = None;
    let mut seasonal_original: Option<String> = None;
    let mut upload_anyway = false;
    let mut file: Option<Vec<u8>> = None;
    while let Some(mut field) = form
        .next_field()
        .await
        .map_err(|_| bad_form("Couldn't read the form data."))?
    {
        match field.name() {
            Some("file") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|err| {
                    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
                        upload::too_large_for(&emote_limits)
                    } else {
                        bad_form("Couldn't read the uploaded file.")
                    }
                })? {
                    if bytes.len() + chunk.len() > emote_limits.max_bytes {
                        return Err(upload::too_large_over(
                            &emote_limits,
                            bytes.len() + chunk.len(),
                        ));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                file = Some(bytes);
            }
            Some(key @ ("name" | "tags")) => {
                let key = key.to_owned();
                let text = capped_text(&mut field, 1000).await?;
                if key == "name" {
                    name = Some(text);
                } else {
                    tags = Some(text);
                }
            }
            Some(key @ ("zero_width" | "private" | "nsfw" | "keep_unlisted" | "upload_anyway")) => {
                let key = key.to_owned();
                let text = capped_text(&mut field, 16).await?;
                let on = upload::parse_flag(&text)
                    .ok_or_else(|| bad_form("A flag is true or false."))?;
                match key.as_str() {
                    "zero_width" => flags.zero_width = on,
                    "keep_unlisted" => flags.keep_unlisted = on,
                    "upload_anyway" => upload_anyway = on,
                    "private" => private = Some(on),
                    // Kept so old clients sending `nsfw=false` still work; NSFW isn't allowed.
                    _ if on => return Err(upload::nsfw_not_allowed()),
                    _ => {}
                }
            }
            Some("owner_id") => {
                let text = capped_text(&mut field, 64).await?;
                owner_id = Some(crate::public_ids::canonical(&state, &text).await?);
            }
            Some("seasonal_season") => {
                seasonal_season = Some(capped_text(&mut field, 64).await?);
            }
            Some("seasonal_original") => {
                let text = capped_text(&mut field, 64).await?;
                seasonal_original = Some(if text.trim().is_empty() {
                    text
                } else {
                    crate::public_ids::canonical(&state, &text).await?
                });
            }
            Some("visibility") => {
                let text = capped_text(&mut field, 16).await?;
                visibility = Some(
                    text.parse()
                        .map_err(|_| bad_form("Visibility must be public or private."))?,
                );
            }
            _ => {
                return Err(bad_form(
                    "Unknown form field. Allowed fields: name, tags, zero_width, private, keep_unlisted, visibility, owner_id, seasonal_season, seasonal_original, upload_anyway, and file.",
                ));
            }
        }
    }
    let chosen = EmoteVisibility::after(EmoteVisibility::Public, visibility, private)
        .ok_or_else(|| bad_form("`visibility` and `private` say different things."))?;
    (flags.private, flags.unlisted) = chosen.flags();
    let name = name.ok_or_else(|| bad_form("Enter a name for the emote."))?;
    let file = file.ok_or_else(|| bad_form("Attach the image as `file`."))?;
    let seasonal = upload::seasonal_fields(
        seasonal_season,
        seasonal_original,
        &flags,
        ip.as_ref().map_or("", |axum::Extension(ip)| ip.0.as_str()),
    )?;
    let emote = upload::upload(
        &state,
        &caller,
        upload::Upload {
            name,
            tags: upload::split_tags(tags.as_deref()),
            flags,
            owner_id,
            file: file.into(),
            country: upload::request_country(&state, &headers),
            seasonal,
            upload_anyway,
        },
    )
    .await?;
    let mut body = crate::public_ids::publish(&state, &emote).await?;
    if let serde_json::Value::Object(map) = &mut body {
        map.insert(
            "limits_used".to_owned(),
            serde_json::to_value(limits_used("emote", &emote_limits))
                .map_err(|_| ApiError::internal())?,
        );
    }
    Ok((StatusCode::ACCEPTED, Json(body)))
}

/// The limits an upload was checked under, as the answer reports them.
pub(crate) fn limits_used(kind: &str, limits: &cyex_tv_media::Limits) -> LimitsUsed {
    LimitsUsed {
        kind: kind.to_owned(),
        max_bytes: cyex_tv_shared::limit_errors::n(limits.max_bytes),
        max_side: limits.max_side,
        max_frames: limits.max_frames,
    }
}

/// Reads a multipart file field under the bigger of the uploader's badge and paint caps.
async fn file_field(
    field: &mut axum::extract::multipart::Field<'_>,
    bad_form: impl Fn(&str) -> ApiError,
    limits: &cyex_tv_media::Limits,
) -> ApiResult<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|err| {
        if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
            upload::too_large_for(limits)
        } else {
            bad_form("Couldn't read the uploaded file.")
        }
    })? {
        if bytes.len() + chunk.len() > limits.max_bytes {
            return Err(upload::too_large_over(limits, bytes.len() + chunk.len()));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Upload a badge or paint picture (staff, `cosmetics.manage`, or `cosmetics.badges` or `cosmetics.paints` for that kind).
///
/// The worker makes its files (WebP and AVIF) under `cosmetics/`; poll `cosmeticImage(id)` until
/// `ready`, then use the ID in `createBadge` or `createPaint`.
///
/// Badges follow the cyex badge size ladder: square 18, 36 and 72 px (`1x`, `2x`, `4x`), then
/// 128, 256 and 512 px (`128.webp`, `256.webp`, `512.webp`), all scaled from one 512 px master.
/// PNG, APNG, JPEG, WebP, GIF or AVIF, square, at least 72×72 px (at most 2048), up to 24 MB. Animated:
/// at most 500 frames, 10 seconds and 131 MP (width × height × frames), and at most 512 KB per
/// chat size once converted (sizes up to 128 px play at 25 fps, then 20 fps and a lower quality
/// if that is what fits); 128, 256 and 512 px animate only within 1, 2 and 4 MB (their
/// `_static` files always exist). Paints: the same file types, up to 8 MB, and the same animation limits
/// (500 frames, 10 seconds, 131 MP; 64 and 128 px play at 25 fps); at least 64 px tall, at most 8:1 wide, up to 4096 px a side.
/// Made at 64, 128, 256 and 512 px tall (`1x`, `2x`, `4x`, `512`), never above the original, the
/// 512 px animated only within 4 MB.
///
/// The same bytes give the same picture again; for a badge made before the larger sizes, they
/// are made then (as `remakeCosmeticImage` does).
#[utoipa::path(
    post,
    path = "/v1/cosmetics/images",
    tag = "cosmetics",
    request_body(content = UploadCosmeticImage, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Accepted. Files are processing (`state` starts as `processing`, then becomes `ready`). `id`, `state`, `files`, and `limits_used` match the `POST /v1/emotes` response (`UploadResult`).", body = CosmeticImageUploaded),
        (status = 400, description = "`bad_form`, or `bad_kind` (kind is badge or paint).", body = ErrorBody),
        (status = 401, description = "`signed_out`.", body = ErrorBody),
        (status = 403, description = "`restricted`, `forbidden` (needs `cosmetics.manage`, or `cosmetics.badges` or `cosmetics.paints` for that kind), or `bad_origin` for a cookie from another site.", body = ErrorBody),
        (status = 409, description = "Not used for pictures; `too_many_pending` applies only to emotes.", body = ErrorBody),
        (status = 413, description = "`too_large`: over the byte cap (24 MB for a badge; 8 MB for a paint unless the account's role says otherwise), or the side or frame cap. For bytes, `details` has the cap and the size sent.", body = ErrorBody),
        (status = 415, description = "`unsupported_format`: not PNG, APNG, GIF, WebP, JPEG or AVIF.", body = ErrorBody),
        (status = 422, description = "`invalid_image` (doesn't decode), or `bad_dimensions`; emotes also `blocked`.", body = ErrorBody),
        (status = 429, description = "`rate_limited`: the per-account cosmetics limit (300 changes an hour).", body = ErrorBody),
        (status = 503, description = "`unavailable`: storage isn't reachable.", body = ErrorBody)
    )
)]
async fn upload_cosmetic_image(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<CosmeticImageUploaded>)> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    no_app_scope(&caller)?;
    // Staff only, and no per-IP limit here: refuse anyone else before reading the body.
    {
        let mut conn = crate::errors::conn(&state).await?;
        crate::catalog::require_any(&mut conn, &caller, crate::cosmetics::ANY_KIND).await?;
    }
    let _place = upload::take_in(&state, caller.account_id)?;
    let own = state.limits.load(&state.db, caller.account_id).await;
    let (badge_limits, paint_limits) = (own.media(MediaKind::Badge), own.media(MediaKind::Paint));
    let bad_form = |message: &str| ApiError::new(StatusCode::BAD_REQUEST, "bad_form", message);
    let mut kind = None;
    let mut file: Option<Vec<u8>> = None;
    while let Some(mut field) = form.next_field().await.map_err(|err| {
        // A body over the upload limit can fail here, before the file field is read.
        if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
            upload::too_large_for(&badge_limits)
        } else {
            bad_form("Couldn't read the form data.")
        }
    })? {
        match field.name() {
            Some("file") if file.is_none() => {
                // The kind may come after the file; then the bigger cap counts here, and the kind's
                // own when the picture is decoded.
                let cap = match kind {
                    Some(CosmeticKind::Badge) => badge_limits,
                    Some(CosmeticKind::Paint) => paint_limits,
                    None if badge_limits.max_bytes >= paint_limits.max_bytes => badge_limits,
                    None => paint_limits,
                };
                file = Some(file_field(&mut field, bad_form, &cap).await?);
            }
            Some("kind") if kind.is_none() => {
                let text = capped_text(&mut field, 64).await?;
                kind = Some(CosmeticKind::parse(text.trim()).ok_or_else(|| {
                    ApiError::new(
                        StatusCode::BAD_REQUEST,
                        "bad_kind",
                        "kind is badge or paint.",
                    )
                })?);
            }
            _ => {
                return Err(bad_form(
                    "Unknown or duplicate form field. Allowed fields: kind and file.",
                ));
            }
        }
    }
    let kind = kind.ok_or_else(|| bad_form("Specify kind=badge or kind=paint."))?;
    let file = file.ok_or_else(|| bad_form("Attach the image as `file`."))?;
    let image = cosmetics::upload_image(&state, &caller, kind, file.into()).await?;
    let used = match kind {
        CosmeticKind::Badge => limits_used("badge", &badge_limits),
        CosmeticKind::Paint => limits_used("paint", &paint_limits),
    };
    let image_state = if image.ready { "ready" } else { "processing" };
    Ok((
        StatusCode::ACCEPTED,
        Json(CosmeticImageUploaded {
            image,
            state: image_state.to_owned(),
            limits_used: used,
        }),
    ))
}

/// Upload a profile picture (subscribers, ADR 0051).
///
/// PNG, APNG, GIF, WebP, JPEG or AVIF, up to 8 MB, sides up to 2048 px; animated at most 250 frames,
/// 15 seconds, and width × height × frames up to 150 million pixels, and at most 2 MB per size
/// once converted. A picture that isn't square is cut to its centred square. Made at 32, 64,
/// 128 and 256 px (`1x`, `2x`, `4x`, `8x`; an animated one also `_static`), under
/// `avatars/{sha256}/`. It becomes your picture at once and shows once `READY` (`myAvatars`);
/// the oldest of 5 kept is dropped. At most 10 uploads an hour.
#[utoipa::path(
    post,
    path = "/v1/me/avatar",
    tag = "avatars",
    request_body(content = UploadAvatar, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Accepted. The picture is `PROCESSING` until its files are made.", body = MyAvatars),
        (status = 400, description = "`bad_form`.", body = ErrorBody),
        (status = 401, description = "`signed_out`.", body = ErrorBody),
        (status = 403, description = "`subscription_required`, `avatar_restricted` (staff stopped your uploads; the message says until when), `insufficient_scope` or `bad_origin`.", body = ErrorBody),
        (status = 413, description = "`too_large`: over the byte, side, frame or animated size cap.", body = ErrorBody),
        (status = 415, description = "`unsupported_format`: not PNG, APNG, GIF, WebP, JPEG or AVIF.", body = ErrorBody),
        (status = 422, description = "`invalid_image` (doesn't decode).", body = ErrorBody),
        (status = 429, description = "`rate_limited`: 10 uploads an hour, or the per-IP limit.", body = ErrorBody),
        (status = 503, description = "`unavailable`: storage isn't reachable.", body = ErrorBody)
    )
)]
async fn upload_avatar(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<MyAvatars>)> {
    let caller = caller.ok_or_else(|| ApiError::from(AuthError::SignedOut))?;
    no_app_scope(&caller)?;
    crate::linked_accounts::may_upload(&caller)?;
    // Refuse a non-subscriber or a stopped account before taking in up to 8 MB.
    {
        let mut conn = crate::errors::conn(&state).await?;
        avatars::may_upload(&mut conn, caller.account_id).await?;
    }
    let _place = upload::take_in(&state, caller.account_id)?;
    let limits = cyex_tv_media::AvatarRules::limits();
    let bad_form = |message: &str| ApiError::new(StatusCode::BAD_REQUEST, "bad_form", message);
    let mut file: Option<Vec<u8>> = None;
    while let Some(mut field) = form.next_field().await.map_err(|err| {
        if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
            upload::too_large_for(&limits)
        } else {
            bad_form("Couldn't read the form data.")
        }
    })? {
        match field.name() {
            Some("file") if file.is_none() => {
                file = Some(file_field(&mut field, bad_form, &limits).await?);
            }
            _ => {
                return Err(bad_form(
                    "Unknown or duplicate form field. Allowed field: file.",
                ));
            }
        }
    }
    let file = file.ok_or_else(|| bad_form("Attach the image as `file`."))?;
    let mine = avatars::upload(&state, &caller, file.into()).await?;
    Ok((StatusCode::ACCEPTED, Json(mine)))
}

// Chat-client reads: public, no auth, `ETag` and `Cache-Control`.

/// How one read may be cached (API review 2026-11-26, item 10). One table, [`ReadCache`]'s
/// constants: how long it is fresh (`max-age`; then `If-None-Match` gets a cheap 304), how long
/// a stale copy may be served while a fresh one is fetched (`stale-while-revalidate`), and how
/// long when the API is failing (`stale-if-error`). Live updates (the events socket) push
/// changes sooner than any of these.
///
/// Every read here is the same for everyone, so they are `public`; they vary only by
/// `Accept-Encoding`. `GET /v1/accounts/{id}/subscription` is the exception: billing staff and the
/// account itself see more, so it also varies by `Cookie` and `Authorization`, and a signed-in
/// answer is `private`, never kept by a shared cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadCache {
    max_age: u32,
    stale_while_revalidate: u32,
    stale_if_error: u32,
    /// What the answer depends on besides the URL, for `Vary`.
    vary: &'static str,
}

impl ReadCache {
    const fn new(max_age: u32, stale_while_revalidate: u32, stale_if_error: u32) -> Self {
        Self {
            max_age,
            stale_while_revalidate,
            stale_if_error,
            vary: "Accept-Encoding",
        }
    }

    /// A channel's active set pointer: the one thing a chat client polls, and what a set switch
    /// changes. Short.
    const CHANNEL: Self = Self::new(10, 30, 300);
    /// An account found by a platform ID (ADR 0084): a profile, cosmetics and set pointers. Short,
    /// since a role, a block or a pick isn't pushed to clients.
    const USER: Self = Self::new(15, 30, 300);
    /// A set and its emotes, and a page of them.
    const SET: Self = Self::new(30, 60, 600);
    /// What changed in a set since a version (`?since=`, ADR 0035): as short as the set, so a
    /// poll never sees an older delta than the set itself.
    const SET_CHANGES: Self = Self::new(30, 60, 600);
    /// The global set changes rarely (staff edit it): longer, and long past an outage.
    const GLOBAL_SET: Self = Self::new(300, 600, 86_400);
    /// One emote object (its files never change; its name and state rarely).
    const EMOTE: Self = Self::new(30, 60, 86_400);
    /// The limits are configuration: they change on a deploy or a role edit.
    const LIMITS: Self = Self::new(300, 600, 86_400);
    /// Badges and paints, the same for everyone.
    const COSMETICS: Self = Self::new(60, 120, 3600);
    /// Owner and active counts per cosmetic: a tally, a minute old at most.
    const COSMETIC_COUNTS: Self = Self::new(60, 120, 600);
    /// An account's sub age: a minute old at most. A hidden account's answer depends on who asks
    /// (itself and billing staff see it), so a signed-in answer is `private`.
    const SUBSCRIPTION_AGE: Self = Self {
        max_age: 60,
        stale_while_revalidate: 120,
        stale_if_error: 600,
        vary: "Accept-Encoding, Cookie, Authorization",
    };
    /// What chatters show; changes come as `user.cosmetics_updated`.
    const USER_COSMETICS: Self = Self::new(30, 60, 600);
    /// cyex deck badges (ADR 0101): a copy read every 5 minutes, so nothing is gained by less.
    const DECK_BADGES: Self = Self::new(60, 300, 86_400);
    /// What chatters' profile pictures are (ADR 0051): as short as cosmetics for users, so a
    /// lapsed subscription or a removed picture is gone from it within 30 s (90 s from a cache
    /// serving stale while it fetches).
    const USER_AVATARS: Self = Self::new(30, 60, 600);
    /// The screen a channel shows while offline (ADR 0093): the same reasons, the same times.
    pub(crate) const OFFLINE_SCREEN: Self = Self::new(30, 60, 600);

    /// The `Cache-Control` of a public answer.
    fn public_header(self) -> String {
        format!(
            "public, max-age={}, stale-while-revalidate={}, stale-if-error={}",
            self.max_age, self.stale_while_revalidate, self.stale_if_error
        )
    }

    /// The `Cache-Control` of an answer for a signed-in client: its own browser may keep it, no
    /// shared cache.
    fn private_header(self) -> String {
        format!("private, max-age={}", self.max_age)
    }

    /// The `Cache-Control` of a public "not found": short, so an ID that names nothing (a typo,
    /// a deleted set, a channel not on cyex.tv yet) is answered by the shared cache for a moment
    /// instead of reaching the database each time, and never longer than the read itself.
    fn not_found_header(self) -> String {
        format!(
            "public, max-age={}, stale-while-revalidate={}",
            self.max_age.min(NOT_FOUND_MAX_AGE),
            self.stale_while_revalidate.min(NOT_FOUND_STALE)
        )
    }

    /// Whether the answer to this request is the same for everyone, so it is marked `public`.
    /// Only the sub age depends on who asks; its signed-in answers stay out of shared caches.
    fn is_public_for(self, headers: &HeaderMap) -> bool {
        !(self.vary.contains("Cookie") && names_an_account(headers))
    }
}

/// How long a public "not found" is fresh at most, and how long it may be served stale while a
/// fresh answer is fetched (seconds).
const NOT_FOUND_MAX_AGE: u32 = 30;
const NOT_FOUND_STALE: u32 = 60;

/// Whether the request names an account (a session cookie or an `Authorization` header), so a
/// shared cache must not keep the answer for others.
fn names_an_account(headers: &HeaderMap) -> bool {
    headers.contains_key(axum::http::header::COOKIE)
        || headers.contains_key(axum::http::header::AUTHORIZATION)
}

/// The body and strong `ETag` (a hash of the body) of a read's answer.
fn built<T: Serialize>(value: &T) -> ApiResult<Arc<Body>> {
    let json = serde_json::to_vec(value).map_err(|_| ApiError::internal())?;
    Ok(Arc::new(Body::hashed(json)))
}

/// How a read's body may be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    /// As it is. For answers built for this request alone: compressing each one would cost
    /// more than it saves here (the CDN compresses on the way out).
    Identity,
    /// Gzipped when the client accepts it. For answers from the read cache, which keeps the
    /// gzipped body with the entry, so it is made once.
    Negotiated,
}

/// Whether `Accept-Encoding` takes gzip (`gzip` or `x-gzip`, not refused with `q=0`).
fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|part| {
            let mut params = part.split(';');
            let coding = params.next().unwrap_or_default().trim();
            let refused = params.any(|p| {
                let p = p.trim().to_ascii_lowercase();
                p.strip_prefix("q=")
                    .and_then(|q| q.trim().parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            (coding.eq_ignore_ascii_case("gzip") || coding.eq_ignore_ascii_case("x-gzip"))
                && !refused
        })
}

/// Answers JSON with a strong `ETag` (a hash of the body), or `304` when `If-None-Match` has it.
pub(crate) fn cached<T: Serialize>(
    headers: &HeaderMap,
    value: &T,
    cache: ReadCache,
) -> ApiResult<Response> {
    let body = built(value)?;
    respond(headers, &body, cache, Encoding::Identity)
}

/// The tag of the gzipped form of a body whose plain tag is `etag`: `"<hash>"` becomes `"<hash>-gz"`.
fn gzip_etag(etag: &str) -> String {
    match etag.strip_suffix('"') {
        Some(open) => format!("{open}-gz\""),
        None => format!("{etag}-gz"),
    }
}

/// `cached` for an answer already built. The gzipped form has its own `ETag` (`gzip_etag`); the
/// answer carries the tag of the form it sends, and `If-None-Match` accepts either, weak or strong.
fn respond(
    headers: &HeaderMap,
    body: &Body,
    cache: ReadCache,
    encoding: Encoding,
) -> ApiResult<Response> {
    let plain_tag = body.etag.as_str();
    // The gzipped body is another representation, so it has its own strong tag (RFC 9110 8.8.3).
    let gzipped = (encoding == Encoding::Negotiated && accepts_gzip(headers))
        .then(|| body.gzip())
        .flatten();
    let gzip_tag = gzip_etag(plain_tag);
    let etag = if gzipped.is_some() {
        gzip_tag.as_str()
    } else {
        plain_tag
    };
    // Either form's tag (weak or strong) revalidates; the answer carries the one for its encoding.
    let response = if has_tag(headers, &[plain_tag, &gzip_tag]) {
        StatusCode::NOT_MODIFIED.into_response()
    } else if let Some(gzipped) = gzipped {
        (
            [
                (CONTENT_TYPE, "application/json"),
                (CONTENT_ENCODING, "gzip"),
            ],
            gzipped,
        )
            .into_response()
    } else if body.is_packed() {
        in_pieces(body.plain(bytes::Bytes::new(), bytes::Bytes::new()))
    } else {
        ([(CONTENT_TYPE, "application/json")], body.json.clone()).into_response()
    };
    marked(response, headers, etag, cache)
}

/// JSON sent a piece at a time.
fn in_pieces(pieces: read_cache::Pieces) -> Response {
    (
        [(CONTENT_TYPE, "application/json")],
        axum::body::Body::from_stream(stream::iter(pieces)),
    )
        .into_response()
}

/// Whether `If-None-Match` has one of `tags`, weak or strong.
fn has_tag(headers: &HeaderMap, tags: &[&str]) -> bool {
    headers
        .get(IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',').map(str::trim).any(|t| {
                let t = t.strip_prefix("W/").unwrap_or(t);
                t == "*" || tags.contains(&t)
            })
        })
}

/// `response` with its `ETag`, and the `Cache-Control` and `Vary` of `cache`.
fn marked(
    mut response: Response,
    headers: &HeaderMap,
    etag: &str,
    cache: ReadCache,
) -> ApiResult<Response> {
    let control = if cache.is_public_for(headers) {
        cache.public_header()
    } else {
        cache.private_header()
    };
    let out = response.headers_mut();
    out.insert(
        ETAG,
        HeaderValue::from_str(etag).map_err(|_| ApiError::internal())?,
    );
    out.insert(
        CACHE_CONTROL,
        HeaderValue::from_str(&control).map_err(|_| ApiError::internal())?,
    );
    out.append(VARY, HeaderValue::from_static(cache.vary));
    Ok(response)
}

/// The `404 not_found` of a public read. Where the `200` would have been `public`, so is this
/// one, briefly, with the same `Vary`; an answer that depends on who asks is left unmarked.
fn not_found(headers: &HeaderMap, cache: ReadCache) -> Response {
    let mut response = catalog::not_found().into_response();
    if cache.is_public_for(headers)
        && let Ok(control) = HeaderValue::from_str(&cache.not_found_header())
    {
        let out = response.headers_mut();
        out.insert(CACHE_CONTROL, control);
        out.append(VARY, HeaderValue::from_static(cache.vary));
    }
    response
}

/// A public read through the instance's read cache (`read_cache`): built once for everyone
/// asking at the same time, answered with its `ETag`, `404` when there is nothing.
async fn shared_read<T, F, Fut>(
    state: &AppState,
    headers: &HeaderMap,
    key: Option<String>,
    cache: ReadCache,
    load: F,
) -> ApiResult<Response>
where
    T: Serialize,
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = ApiResult<Option<T>>>,
{
    let build = || async move {
        match load().await? {
            // Account, emote and set IDs by Snowflake (ADR 0027), built into the cached body.
            Some(value) => built(&crate::public_ids::publish(state, &value).await?).map(Some),
            None => Ok(None),
        }
    };
    let answer = match key {
        Some(key) => state.reads.get_or_load(&key, build).await?,
        None => build().await?,
    };
    kept(headers, &answer, cache)
}

/// Answers what the read cache has for a read.
fn kept(headers: &HeaderMap, answer: &read_cache::Cached, cache: ReadCache) -> ApiResult<Response> {
    match answer {
        Some(body) => respond(headers, body, cache, Encoding::Negotiated),
        None => Ok(not_found(headers, cache)),
    }
}

/// A channel and its active set ID. Poll this, then fetch the set.
#[utoipa::path(
    get,
    path = "/v1/channels/{platform}/{id}",
    tag = "reads",
    params(
        ("platform" = Platform, Path, description = "`twitch` or `kick`."),
        ("id" = String, Path, description = "The broadcaster's platform user ID.")
    ),
    responses(
        (status = 200, body = Channel),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no cyex.tv account has this channel.", body = ErrorBody)
    )
)]
async fn get_channel(
    State(state): State<AppState>,
    Path((raw, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let platform = platform(&raw)?;
    let Some(key) = read_cache::channel_key(platform, &id) else {
        return Ok(not_found(&headers, ReadCache::CHANNEL));
    };
    shared_read(&state, &headers, Some(key), ReadCache::CHANNEL, || {
        catalog::channel(&state, None, platform, &id)
    })
    .await
}

/// The answer of `GET /v1/sets/{id}`: the set, or with `since` what changed since that version.
#[derive(Serialize, utoipa::ToSchema)]
#[allow(dead_code)]
#[serde(untagged)]
enum SetOrChanges {
    Set(EmoteSet),
    Changes(SetChanges),
}

/// How many versions back a delta read is kept in the read cache.
const SET_CHANGES_KEPT_BACK: i64 = 16;

/// Whether a delta answer stays in the read cache: a true delta (not a resync carrying the whole
/// set) from at most [`SET_CHANGES_KEPT_BACK`] versions ago.
fn is_kept_delta(changes: &SetChanges) -> bool {
    !changes.full && changes.version.saturating_sub(changes.since) <= SET_CHANGES_KEPT_BACK
}

/// A set with its emotes, and its `version` (ADR 0035).
///
/// With `since` (a `version` you hold), only what changed after it: a `SetChanges` with the
/// members added, renamed and updated (apply as upserts by emote ID) and `removed_ids` (deletes).
/// `full: true` with the whole set in `set` when the change log no longer reaches back that far
/// (7 days or 1.000 versions), `since` isn't a version of this set, or an emote in it went private
/// before it was approved. Both answers have an `ETag`.
#[utoipa::path(
    get,
    path = "/v1/sets/{id}",
    tag = "reads",
    params(
        ("id" = String, Path, description = "Set ID: its Snowflake (digits), or legacy ULID during migration."),
        SetQuery
    ),
    responses(
        (status = 200, description = "The set, or a `SetChanges` delta when `since` is provided.", body = SetOrChanges),
        (status = 304, description = "Not modified."),
        (status = 404, body = ErrorBody)
    )
)]
async fn get_set(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<SetQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    // By Snowflake, or by the set's old ULID (ADR 0027).
    let id = crate::public_ids::canonical(&state, &id).await?;
    match (cyex_tv_db::ids::from_text(id.trim()), query.since) {
        (Some(row), Some(since)) => set_since(&state, &headers, row, since).await,
        (Some(row), None) => kept(&headers, &set_body(&state, row).await?, ReadCache::SET),
        (None, _) => Ok(not_found(&headers, ReadCache::SET)),
    }
}

/// A set as anyone sees it, from the read cache: the answer of `GET /v1/sets/{id}`, and each set
/// of the lookups.
async fn set_body(state: &AppState, id: Uuid) -> ApiResult<read_cache::Cached> {
    let load = || async {
        match catalog::open_set(state, None, &cyex_tv_db::ids::to_text(id)).await? {
            Some(set) => catalog::set_body(state, set).await.map(Some),
            None => Ok(None),
        }
    };
    state
        .reads
        .get_or_load(&read_cache::set_key(id), load)
        .await
}

/// The answer of `GET /v1/sets/{id}?since=`.
async fn set_since(
    state: &AppState,
    headers: &HeaderMap,
    id: Uuid,
    since: i64,
) -> ApiResult<Response> {
    // Shared like the set: after a change every client asks for the same delta at once.
    // Only the deltas clients poll are kept, a few versions back; one from long ago is shared by
    // those asking right now and not kept, so one set can't fill the cache with an entry per
    // `since`.
    let key = read_cache::set_changes_key(id, since);
    let recent = std::sync::atomic::AtomicBool::new(true);
    let load = || async {
        let text = cyex_tv_db::ids::to_text(id);
        let changes = catalog::set_changes(state, &Reader::Rest, None, &text, since).await?;
        let Some((changes, places)) = changes else {
            return Ok(None);
        };
        if !is_kept_delta(&changes) {
            recent.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if changes.full {
            // The set itself, shared with everyone who reads it whole ([`resync`]).
            drop(places);
            return set_body(state, id).await;
        }
        built(&crate::public_ids::publish(state, &changes).await?).map(Some)
    };
    let read = state.reads.get_or_load(&key, load).await;
    if !recent.load(std::sync::atomic::Ordering::Relaxed) {
        state.reads.forget(&key);
    }
    let answer = read?;
    if let Some(body) = &answer
        && let Some(start) = body.resync()
    {
        return resync(headers, body, start, since);
    }
    kept(headers, &answer, ReadCache::SET_CHANGES)
}

/// Sends a set's body as a full resync to someone who asked from `since`, without copying the set.
/// `start` stands before the set; the version asked from, the only thing that differs, after it. A
/// packed body goes out gzipped to a client that takes it, under a tag of its own as in
/// [`respond`]; any other as it is.
fn resync(
    headers: &HeaderMap,
    body: &Body,
    start: &bytes::Bytes,
    since: i64,
) -> ApiResult<Response> {
    let plain_tag = format!("{}-{since}\"", body.etag.trim_end_matches('"'));
    let gzip_tag = gzip_etag(&plain_tag);
    let end = bytes::Bytes::from(format!(",\"since\":{since}}}"));
    let gzipped = accepts_gzip(headers)
        .then(|| body.gzip_between(start, &end))
        .flatten();
    let etag = if gzipped.is_some() {
        &gzip_tag
    } else {
        &plain_tag
    };
    let response = if has_tag(headers, &[&plain_tag, &gzip_tag]) {
        StatusCode::NOT_MODIFIED.into_response()
    } else if let Some(parts) = gzipped {
        let parts = parts.map(Ok::<_, std::convert::Infallible>);
        (
            [
                (CONTENT_TYPE, "application/json"),
                (CONTENT_ENCODING, "gzip"),
            ],
            axum::body::Body::from_stream(stream::iter(parts)),
        )
            .into_response()
    } else {
        in_pieces(body.plain(start.clone(), end))
    };
    marked(response, headers, etag, ReadCache::SET_CHANGES)
}

/// Several sets at once, in the order asked (ADR 0035): what `GET /v1/sets/{id}` answers for
/// each, without private emotes nobody approved. Unknown and hidden sets are left out. Counts as
/// one read per ID sent (the same as asking for each set on its own), and each set comes from the
/// same per-instance cache as `GET /v1/sets/{id}`. The answer is sent set by set as they are read.
#[utoipa::path(
    post,
    path = "/v1/sets/lookup",
    tag = "reads",
    request_body = SetsLookup,
    responses(
        (status = 200, body = SetsLookupResult),
        (status = 400, description = "`too_many`: more than 25 set IDs.", body = ErrorBody)
    )
)]
async fn lookup_sets(
    State(state): State<AppState>,
    ip: Option<axum::Extension<crate::limits::ClientIp>>,
    key: Option<axum::Extension<crate::developers::KeyUse>>,
    Json(lookup): Json<SetsLookup>,
) -> ApiResult<Response> {
    if lookup.ids.len() > catalog::SETS_LOOKUP_LIMIT {
        return Err(catalog::too_many_ids(
            "sets",
            catalog::SETS_LOOKUP_LIMIT,
            lookup.ids.len(),
        ));
    }
    let ip = ip.map(|axum::Extension(ip)| ip.0).unwrap_or_default();
    let key = key.map(|axum::Extension(k)| k);
    // The request itself took one read; the other IDs take one each.
    let quota = match crate::limits::take_reads(&state, &ip, key.as_ref(), lookup.ids.len(), 1) {
        Ok(quota) => quota,
        Err((wait, quota)) => return Ok(crate::limits::too_many_quota(wait, quota)),
    };
    let ids = crate::public_ids::canonical_many(&state, &lookup.ids).await?;
    let mut ids = catalog::distinct_ids(&ids).into_iter();
    // Up to the first set before the answer starts: a database that is down is still an error.
    let mut first = None;
    while first.is_none()
        && let Some(id) = ids.next()
    {
        first = set_body(&state, id).await?;
    }
    let ready = VecDeque::from([bytes::Bytes::from_static(b"{\"sets\":[")]);
    let sending = SendingSets {
        state,
        ready,
        set: first.map(|body| body.plain(bytes::Bytes::new(), bytes::Bytes::new())),
        ids,
        done: false,
    };
    let mut response = (
        [(CONTENT_TYPE, "application/json")],
        axum::body::Body::from_stream(stream::try_unfold(sending, SendingSets::piece)),
    )
        .into_response();
    if let Some(quota) = quota {
        crate::limits::set_quota(response.headers_mut(), quota);
    }
    Ok(response)
}

/// A lookup's answer on its way out: each set is read once the one before it was sent, so an
/// answer never holds more than one that isn't in the read cache.
struct SendingSets {
    state: AppState,
    ready: VecDeque<bytes::Bytes>,
    /// The set being sent, after what is `ready`.
    set: Option<read_cache::Pieces>,
    ids: std::vec::IntoIter<Uuid>,
    done: bool,
}

impl SendingSets {
    /// The next piece. A set that can't be read breaks the answer off, so that nobody takes it for
    /// a whole one.
    async fn piece(mut self) -> std::io::Result<Option<(bytes::Bytes, Self)>> {
        loop {
            if let Some(piece) = self.ready.pop_front() {
                return Ok(Some((piece, self)));
            }
            if let Some(piece) = self.set.as_mut().and_then(Iterator::next) {
                return Ok(Some((piece?, self)));
            }
            self.set = None;
            if self.done {
                return Ok(None);
            }
            let Some(id) = self.ids.next() else {
                self.done = true;
                self.ready.push_back(bytes::Bytes::from_static(b"]}"));
                continue;
            };
            let set = set_body(&self.state, id)
                .await
                .map_err(|err| std::io::Error::other(err.code))?;
            if let Some(body) = set {
                self.set = Some(body.plain(bytes::Bytes::from_static(b","), bytes::Bytes::new()));
            }
        }
    }
}

/// Several channels of one platform at once, in the order asked (ADR 0035): what
/// `GET /v1/channels/{platform}/{id}` answers for each. Channels not on cyex.tv are left out.
/// Counts as one read.
#[utoipa::path(
    post,
    path = "/v1/channels/lookup",
    tag = "reads",
    request_body = ChannelsLookup,
    responses(
        (status = 200, body = ChannelsLookupResult),
        (status = 400, description = "`too_many`: more than 100 channel IDs.", body = ErrorBody)
    )
)]
async fn lookup_channels(
    State(state): State<AppState>,
    Json(lookup): Json<ChannelsLookup>,
) -> ApiResult<Json<serde_json::Value>> {
    let channels = catalog::channels_by_ids(&state, None, lookup.platform, &lookup.ids).await?;
    Ok(Json(
        crate::public_ids::publish(&state, &ChannelsLookupResult { channels }).await?,
    ))
}

/// The cyex.tv account behind a platform user ID (ADR 0084), like 7TV's `userByConnection`.
///
/// Its profile (id, name, picture, `created_at`, public roles), every linked platform
/// (`connections`; a Twitch or Kick ID shows only when it is the one asked, Discord's always, as
/// on the profile), the badge and paint it shows, and its set IDs: each channel's active set and
/// its personal set. A deleted or blocked account answers `not_found`, like an ID no account
/// has. Cached for 15 seconds (`ETag`); it is dropped early when the account's personal set
/// changes, and a role, block or cosmetic pick shows within the cache time.
#[utoipa::path(
    get,
    path = "/v1/users/{platform}/{id}",
    tag = "reads",
    params(
        ("platform" = Platform, Path, description = "`twitch`, `kick` or `discord`."),
        ("id" = String, Path, description = "That platform's user ID.")
    ),
    responses(
        (status = 200, body = UserByConnection),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no cyex.tv account has this connection, or it is deleted or blocked.", body = ErrorBody)
    )
)]
async fn get_user(
    State(state): State<AppState>,
    Path((raw, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let platform = platform(&raw)?;
    let Some(key) = read_cache::user_key(platform, &id) else {
        return Ok(not_found(&headers, ReadCache::USER));
    };
    shared_read(&state, &headers, Some(key), ReadCache::USER, || {
        catalog::user_by_connection(&state, platform, &id)
    })
    .await
}

/// Several accounts at once by platform user ID, in the order asked: what
/// `GET /v1/users/{platform}/{id}` answers for each, any mix of platforms. Unknown, deleted and
/// blocked ones are left out. Counts as one read per ID sent, and each answer comes from the same
/// per-instance cache as the single read.
#[utoipa::path(
    post,
    path = "/v1/users/lookup",
    tag = "reads",
    request_body = UsersLookup,
    responses(
        (status = 200, body = UsersLookupResult),
        (status = 400, description = "`too_many`: more than 100 IDs.", body = ErrorBody)
    )
)]
async fn lookup_users(
    State(state): State<AppState>,
    ip: Option<axum::Extension<crate::limits::ClientIp>>,
    key: Option<axum::Extension<crate::developers::KeyUse>>,
    Json(lookup): Json<UsersLookup>,
) -> ApiResult<Response> {
    let pairs = catalog::lookup_pairs(&lookup.users)?;
    let ip = ip.map(|axum::Extension(ip)| ip.0).unwrap_or_default();
    let key = key.map(|axum::Extension(k)| k);
    // The request itself took one read; the other IDs take one each.
    let quota = match crate::limits::take_reads(&state, &ip, key.as_ref(), pairs.len(), 1) {
        Ok(quota) => quota,
        Err((wait, quota)) => return Ok(crate::limits::too_many_quota(wait, quota)),
    };
    let mut json = b"{\"users\":[".to_vec();
    let mut first = true;
    for (platform, id) in &pairs {
        let Some(cache_key) = read_cache::user_key(*platform, id) else {
            continue;
        };
        let body = match state.reads.peek(&cache_key) {
            Some(cached) => cached,
            None => {
                let body = match catalog::user_by_connection(&state, *platform, id).await? {
                    Some(user) => Some(built(&crate::public_ids::publish(&state, &user).await?)?),
                    None => None,
                };
                state.reads.put(&cache_key, body.clone());
                body
            }
        };
        let Some(body) = body else { continue };
        if !first {
            json.push(b',');
        }
        first = false;
        json.extend_from_slice(&body.json);
    }
    json.extend_from_slice(b"]}");
    let mut response = ([(CONTENT_TYPE, "application/json")], json).into_response();
    if let Some(quota) = quota {
        crate::limits::set_quota(response.headers_mut(), quota);
    }
    Ok(response)
}

/// Every upload and field limit: per kind (emote, badge, paint) the file size, side, frames,
/// pixels and duration, the name and tag lengths and the per-IP rates. The same for everyone, so
/// `account` is empty here; the GraphQL `limits` query adds the signed-in caller's own limits.
#[utoipa::path(
    get,
    path = "/v1/limits",
    tag = "reads",
    responses((status = 200, body = PublicLimits), (status = 304, description = "Not modified."))
)]
async fn get_limits(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let limits = crate::public_limits::load(&state, None).await;
    cached(&headers, &limits, ReadCache::LIMITS)
}

/// A page of a set's emotes, oldest first, for clients that read big sets in parts (cursor
/// paging, ADR 0030). `next` (and the `Link: <...>; rel="next"` header) is where the following
/// page starts; it is null, and the header missing, on the last page. Private emotes nobody
/// approved are left out, as in `GET /v1/sets/{id}`.
#[utoipa::path(
    get,
    path = "/v1/sets/{id}/emotes",
    tag = "reads",
    params(
        ("id" = String, Path, description = "Set ID: its Snowflake (digits), or legacy ULID during migration."),
        SetEmotesQuery
    ),
    responses(
        (status = 200, body = SetEmotePage, headers(("Link" = String, description = "`<...>; rel=\"next\"`: the next page, when there is one."))),
        (status = 304, description = "Not modified."),
        (status = 400, description = "`bad_cursor`: `after` isn't a cursor this list gave out.", body = ErrorBody),
        (status = 404, body = ErrorBody)
    )
)]
async fn get_set_emotes(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<SetEmotesQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let asked = id.trim().to_owned();
    let id = crate::public_ids::canonical(&state, &id).await?;
    let page = catalog::set_emotes(
        &state,
        None,
        &id,
        None,
        None,
        query.per_page,
        query.after.as_deref(),
    )
    .await?;
    // An unknown or hidden set reads as an empty page; here it is a 404 like `GET /v1/sets/{id}`.
    if page.total == 0 && catalog::open_set(&state, None, &id).await?.is_none() {
        return Err(catalog::not_found());
    }
    // IDs are digits or ULID letters; anything else never names a set (and is no header text).
    let plain = asked.bytes().all(|b| b.is_ascii_alphanumeric());
    let link = page.next.as_deref().filter(|_| plain).map(|next| {
        let per_page = query
            .per_page
            .map(|n| format!("per_page={n}&"))
            .unwrap_or_default();
        format!(
            "</v1/sets/{}/emotes?{per_page}after={next}>; rel=\"next\"",
            asked
        )
    });
    let mut response = cached(
        &headers,
        &crate::public_ids::publish(&state, &page).await?,
        ReadCache::SET,
    )?;
    if let Some(link) = link {
        response.headers_mut().insert(
            LINK,
            HeaderValue::from_str(&link).map_err(|_| ApiError::internal())?,
        );
    }
    Ok(response)
}

/// The cyex.tv global set, shown in every channel.
#[utoipa::path(
    get,
    path = "/v1/sets/global",
    tag = "reads",
    responses((status = 200, body = EmoteSet), (status = 304, description = "Not modified."))
)]
async fn get_global_set(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let load = || async {
        let set = catalog::global_set(&state, None).await?;
        catalog::set_body(&state, set).await.map(Some)
    };
    let answer = state
        .reads
        .get_or_load(read_cache::GLOBAL_SET_KEY, load)
        .await?;
    kept(&headers, &answer, ReadCache::GLOBAL_SET)
}

/// An emote that is approved, or pending and not private.
#[utoipa::path(
    get,
    path = "/v1/emotes/{id}",
    tag = "reads",
    params(("id" = String, Path, description = "Emote ID: its Snowflake (digits), or legacy ULID during migration.")),
    responses(
        (status = 200, body = Emote),
        (status = 301, description = "This emote was merged into another (ADR 0040). Follow the `Location` header (`/v1/emotes/{id}`) to the replacement emote."),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no such emote, or a private one nobody approved.", body = ErrorBody)
    )
)]
async fn get_emote(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let id = crate::public_ids::canonical(&state, &id).await?;
    let key = cyex_tv_db::ids::from_text(id.trim()).map(read_cache::emote_key);
    let read = shared_read(&state, &headers, key, ReadCache::EMOTE, || {
        moderation::emote_live(&state, None, &id)
    })
    .await;
    // Only a miss asks whether the emote was merged (ADR 0040), so live reads cost nothing more.
    match read {
        Ok(miss) if miss.status() == StatusCode::NOT_FOUND => {
            match moderation::merged_target(&state, &id).await? {
                Some(target) => merged_redirect(&state, target).await,
                None => Ok(miss),
            }
        }
        other => other,
    }
}

/// `301 Moved Permanently` to the emote a merged one went to (ADR 0040), by its Snowflake.
async fn merged_redirect(state: &AppState, target: uuid::Uuid) -> ApiResult<Response> {
    let public = crate::public_ids::publics(state, &[target])
        .await?
        .get(&target)
        .map_or_else(|| cyex_tv_db::ids::to_text(target), ToString::to_string);
    let mut response = StatusCode::MOVED_PERMANENTLY.into_response();
    let out = response.headers_mut();
    out.insert(
        LOCATION,
        HeaderValue::from_str(&format!("/v1/emotes/{public}")).map_err(|_| ApiError::internal())?,
    );
    out.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    Ok(response)
}

/// Personal and event sets for up to 100 chatters at once, for clients rendering a chat.
///
/// `sets` holds each chatter's non-empty personal set, as before. `event_holders` lists the
/// further sets of each chatter by ID: personal ones staff made for them (ADR 0120), then event
/// sets they earned (ADR 0044), newest first; `event_sets` has each of those sets once. Show a
/// chatter's personal set first, then these in that order (the first name wins), and none of them
/// where the channel turned personal emotes off. These sets carry a `version`: keep them by ID and refresh them with `POST /v1/sets/lookup` or
/// `GET /v1/sets/{id}?since=` on `set.*` events of their `set:` topic.
#[utoipa::path(
    post,
    path = "/v1/personal-sets/lookup",
    tag = "reads",
    request_body = PersonalLookup,
    responses(
        (status = 200, body = PersonalLookupResult),
        (status = 400, description = "`too_many`: more than 100 user IDs.", body = ErrorBody)
    )
)]
async fn lookup_personal_sets(
    State(state): State<AppState>,
    Json(lookup): Json<PersonalLookup>,
) -> ApiResult<Response> {
    let mut users = catalog::lookup_ids(&lookup.user_ids)?;
    users.sort_unstable();
    let chatters = chatters(&state, lookup.platform, users).await?;
    // The event sets come from the same cache as any set, so a change to one is seen at once.
    let mut looked_at = HashSet::new();
    let mut shown = HashSet::new();
    let mut event_sets = Vec::new();
    for id in chatters.iter().flat_map(|c| &c.held) {
        if looked_at.insert(*id)
            && let Some(set) = set_body(&state, *id).await?
            && !shows_nothing(&set.json)
        {
            shown.insert(*id);
            event_sets.push(set.json.clone());
        }
    }
    let holders: Vec<EventHolderEntry> = chatters
        .iter()
        .map(|c| EventHolderEntry {
            platform_user_id: c.user.clone(),
            set_ids: c
                .held
                .iter()
                .filter(|id| shown.contains(*id))
                .map(|id| cyex_tv_db::ids::to_text(*id))
                .collect(),
        })
        .filter(|holder| !holder.set_ids.is_empty())
        .collect();
    let holders = crate::public_ids::publish(&state, &holders).await?;
    let mut json = b"{\"sets\":".to_vec();
    push_list(
        &mut json,
        chatters.iter().filter_map(|c| c.personal.as_ref()),
    );
    json.extend_from_slice(b",\"event_holders\":");
    serde_json::to_writer(&mut json, &holders).map_err(|_| ApiError::internal())?;
    json.extend_from_slice(b",\"event_sets\":");
    push_list(&mut json, &event_sets);
    json.push(b'}');
    Ok(([(CONTENT_TYPE, "application/json")], json).into_response())
}

/// Adds the JSON list of `items`, each JSON already.
fn push_list<'a>(json: &mut Vec<u8>, items: impl IntoIterator<Item = &'a bytes::Bytes>) {
    json.push(b'[');
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            json.push(b',');
        }
        json.extend_from_slice(item);
    }
    json.push(b']');
}

/// Whether the set `json` has no emotes in it. Quotes in names are escaped, so the first
/// `"emotes":[` is the set's list.
fn shows_nothing(json: &[u8]) -> bool {
    const LIST: &[u8] = b"\"emotes\":[";
    json.windows(LIST.len())
        .position(|w| w == LIST)
        .is_some_and(|at| json.get(at + LIST.len()) == Some(&b']'))
}

/// What a chatter shows in chat.
struct Chatter {
    user: String,
    /// Their entry in `sets`, as JSON.
    personal: Option<bytes::Bytes>,
    /// The event sets they hold, newest earned first.
    held: Vec<Uuid>,
}

/// Lookups that read chatters from the database at the same time.
const CHATTER_READS: usize = 4;
static CHATTER_TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(CHATTER_READS);

/// The `users` in the order given, from the read cache; the missing ones are read together.
async fn chatters(
    state: &AppState,
    platform: Platform,
    users: Vec<String>,
) -> ApiResult<Vec<Chatter>> {
    // Each with the key of their entry.
    let users: Vec<(String, String)> = users
        .into_iter()
        .filter_map(|user| {
            let key = read_cache::chatter_sets_key(platform, &user)?;
            Some((user, key))
        })
        .collect();
    let mut found: HashMap<String, read_cache::Cached> = HashMap::new();
    let look = |found: &mut HashMap<String, read_cache::Cached>| {
        for (user, key) in &users {
            if !found.contains_key(user)
                && let Some(answer) = state.reads.peek(key)
            {
                found.insert(user.clone(), answer);
            }
        }
    };
    look(&mut found);
    if found.len() < users.len() {
        // When a chatter's set changes everyone in the chat asks at once: whoever waited here
        // finds the answer in the cache.
        let _turn = CHATTER_TURNS
            .acquire()
            .await
            .map_err(|_| ApiError::internal())?;
        look(&mut found);
        let (missing, places): (Vec<String>, Vec<read_cache::Reserved>) = users
            .iter()
            .filter(|(user, _)| !found.contains_key(user))
            .map(|(user, key)| (user.clone(), state.reads.reserve(key)))
            .unzip();
        let answers = read_chatters(state, platform, &missing).await?;
        for ((user, place), answer) in missing.into_iter().zip(places).zip(answers) {
            state.reads.fill(place, answer.clone());
            found.insert(user, answer);
        }
    }
    Ok(users
        .into_iter()
        .map(|(user, _)| {
            let answer = found.remove(&user).flatten();
            let (held, personal) = answer.map_or((Vec::new(), None), |body| chatter_parts(&body));
            Chatter {
                user,
                personal,
                held,
            }
        })
        .collect())
}

/// What the read cache keeps of each of `users`, from the database: the JSON list of the event
/// sets they hold (row IDs), then their entry in `sets`, when they have one. `None` for neither.
async fn read_chatters(
    state: &AppState,
    platform: Platform,
    users: &[String],
) -> ApiResult<Vec<read_cache::Cached>> {
    if users.is_empty() {
        return Ok(Vec::new());
    }
    let (owners, sets): (Vec<String>, Vec<OpenSet>) =
        catalog::personal_sets(state, platform, users)
            .await?
            .into_iter()
            .unzip();
    let (sets, _places) = catalog::whole_sets(state, &Reader::Rest, sets).await?;
    let entries: Vec<PersonalSetEntry> = owners
        .iter()
        .zip(sets)
        .map(|(user, set)| PersonalSetEntry {
            platform_user_id: user.clone(),
            set,
        })
        .collect();
    let mut personal: HashMap<String, serde_json::Value> = HashMap::new();
    if let serde_json::Value::Array(entries) = crate::public_ids::publish(state, &entries).await? {
        personal.extend(owners.into_iter().zip(entries));
    }
    let mut held: HashMap<String, Vec<Uuid>> = catalog::held_sets(state, platform, users)
        .await?
        .into_iter()
        .collect();
    users
        .iter()
        .map(|user| -> ApiResult<read_cache::Cached> {
            let (held, personal) = (held.remove(user), personal.remove(user));
            if held.is_none() && personal.is_none() {
                return Ok(None);
            }
            let held: Vec<String> = held
                .unwrap_or_default()
                .into_iter()
                .map(cyex_tv_db::ids::to_text)
                .collect();
            let mut json = serde_json::to_vec(&held).map_err(|_| ApiError::internal())?;
            if let Some(entry) = personal {
                serde_json::to_writer(&mut json, &entry).map_err(|_| ApiError::internal())?;
            }
            // Never sent as it is, so it needs no tag.
            Ok(Some(Arc::new(Body::new(json, String::new()))))
        })
        .collect()
}

/// The two parts of a chatter's kept answer ([`read_chatters`]).
fn chatter_parts(body: &Body) -> (Vec<Uuid>, Option<bytes::Bytes>) {
    // IDs have no brackets, so the first one closes their list.
    let end = body
        .json
        .iter()
        .position(|b| *b == b']')
        .map_or(0, |at| at + 1);
    let held: Vec<String> = serde_json::from_slice(&body.json[..end]).unwrap_or_default();
    let entry = body.json.slice(end..);
    (
        catalog::distinct_ids(&held),
        (!entry.is_empty()).then_some(entry),
    )
}

/// A live or ended event (ADR 0044) by its slug: its set, badges and paints, and how many hold
/// it (never who). Drafts answer `not_found`.
#[utoipa::path(
    get,
    path = "/v1/events/{slug}",
    tag = "reads",
    params(("slug" = String, Path, description = "The event's address, for example `winter-2026`.")),
    responses(
        (status = 200, body = cyex_tv_shared::events::EmoteEvent),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no such event.", body = ErrorBody)
    )
)]
async fn get_event(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (mut event, set) = crate::event_sets::event(&state, None, &slug)
        .await?
        .ok_or_else(catalog::not_found)?;
    let (set, _places) = catalog::whole_set(&state, &Reader::Rest, set).await?;
    event.set = set;
    let value = crate::public_ids::publish(&state, &event).await?;
    cached(&headers, &value, ReadCache::SET)
}

/// Every cyex.tv chat badge and name paint (ADR 0015, 0089), also those nobody holds and that
/// aren't for sale. The same for everyone. Cache it with `If-None-Match`; live changes come as
/// `cosmetic.*` events on the `cosmetics` topic, from the moment one is created.
#[utoipa::path(
    get,
    path = "/v1/cosmetics",
    tag = "cosmetics",
    responses((status = 200, body = CosmeticCatalog), (status = 304, description = "Not modified."))
)]
async fn get_cosmetics(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    shared_read(
        &state,
        &headers,
        Some(read_cache::COSMETICS_KEY.to_owned()),
        ReadCache::COSMETICS,
        || async { cosmetics::catalog(&state).await.map(Some) },
    )
    .await
}

/// Owner and active counts per cosmetic.
///
/// For every badge and paint, by catalog ID: how many accounts own it (`owners`) and
/// how many show it in chat now (`active`), zeros included. The same for everyone and cached for
/// a minute: a tally, not live.
#[utoipa::path(
    get,
    path = "/v1/cosmetics/counts",
    tag = "cosmetics",
    responses((status = 200, body = CosmeticCounts), (status = 304, description = "Not modified."))
)]
async fn get_cosmetic_counts(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let counts = cosmetics::counts(&state).await?;
    cached(&headers, &counts, ReadCache::COSMETIC_COUNTS)
}

/// Owner and active counts of one cosmetic.
///
/// How many accounts own this badge or paint (`owners`) and how many show it in chat now
/// (`active`), by its catalog ID. Handy for a chat bot. Cached for a minute.
#[utoipa::path(
    get,
    path = "/v1/cosmetics/{id}/counts",
    tag = "cosmetics",
    params(("id" = String, Path, description = "The badge's or paint's ID, as in `/v1/cosmetics`.")),
    responses(
        (status = 200, body = CosmeticCount),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no such badge or paint.", body = ErrorBody)
    )
)]
async fn get_cosmetic_count(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    match cosmetics::count(&state, &id).await? {
        Some(count) => cached(&headers, &count, ReadCache::COSMETIC_COUNTS),
        None => Ok(not_found(&headers, ReadCache::COSMETIC_COUNTS)),
    }
}

/// An account's sub age.
///
/// Whether the account is subscribed to cyex.tv now, since when without a gap (`since`,
/// `streak_days`), the days subscribed in total (`total_days`, every run and gifted time
/// included), and who gifted the time running now (`gift`). An anonymous gift, or one whose
/// gifter's account is gone or blocked, answers `anonymous: true` with no `gifter`. Days are
/// whole 24-hour days, UTC; refunded time never counts. A deleted or blocked account answers
/// `not_found`, except to itself and to staff who see billing. Cached for a minute.
#[utoipa::path(
    get,
    path = "/v1/accounts/{id}/subscription",
    tag = "reads",
    params(("id" = String, Path, description = "The cyex.tv account ID (a Snowflake).")),
    responses(
        (status = 200, body = cyex_tv_shared::model::SubscriptionAge),
        (status = 304, description = "Not modified."),
        (status = 404, description = "`not_found`: no such account, or it is deleted or blocked.", body = ErrorBody)
    )
)]
async fn get_subscription_age(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let id = crate::public_ids::canonical(&state, &id).await?;
    let Some(age) = crate::subscription_age::subscription_age(&state, caller.as_ref(), &id).await?
    else {
        return Ok(not_found(&headers, ReadCache::SUBSCRIPTION_AGE));
    };
    let value = crate::public_ids::publish(&state, &age).await?;
    cached(&headers, &value, ReadCache::SUBSCRIPTION_AGE)
}

/// The badge and paint up to 100 chatters show, as catalog IDs. Only chatters showing something
/// are listed; changes come as `user.cosmetics_updated` on their `user:` topics.
///
/// Subscribe to a chatter's topic before you look them up, so you don't miss a change in between.
#[utoipa::path(
    get,
    path = "/v1/cosmetics/users",
    tag = "cosmetics",
    params(UserCosmeticsQuery),
    responses(
        (status = 200, body = UserCosmeticsResult),
        (status = 304, description = "Not modified."),
        (status = 400, description = "`too_many`: more than 100 IDs.", body = ErrorBody),
        (status = 503, description = "`busy`: too many lookups right now. See `Retry-After`.", body = ErrorBody)
    )
)]
async fn get_user_cosmetics(
    State(state): State<AppState>,
    Query(query): Query<UserCosmeticsQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let ids: Vec<String> = query
        .ids
        .split(',')
        .map(str::to_owned)
        .filter(|s| !s.trim().is_empty())
        .collect();
    let users = cosmetics::user_cosmetics(&state, query.platform, &ids).await?;
    cached(
        &headers,
        &UserCosmeticsResult { users },
        ReadCache::USER_COSMETICS,
    )
}

/// The profile pictures of up to 100 chatters (ADR 0051), for chat clients: `custom` is the
/// cyex.tv picture while it shows (a subscriber with a ready picture), with every size and both
/// the animated and still files, and `animated_preferred` (the account's choice; a client may
/// let each viewer pick the platform picture, the still or the animated one); `platform_url` is
/// the Twitch or Kick picture cyex.tv last saw. Only chatters with a cyex.tv account are listed.
/// Public and shared-cacheable for 30 s: a lapsed subscription or a staff removal leaves it
/// within 90 s at most, and a removed picture's files are deleted and purged at once.
#[utoipa::path(
    get,
    path = "/v1/avatars/users",
    tag = "avatars",
    params(UserCosmeticsQuery),
    responses(
        (status = 200, body = UserAvatarsResult),
        (status = 304, description = "Not modified."),
        (status = 400, description = "`too_many`: more than 100 IDs.", body = ErrorBody),
        (status = 503, description = "`busy`: too many lookups right now. See `Retry-After`.", body = ErrorBody)
    )
)]
async fn get_user_avatars(
    State(state): State<AppState>,
    Query(query): Query<UserCosmeticsQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let ids: Vec<String> = query
        .ids
        .split(',')
        .map(str::to_owned)
        .filter(|s| !s.trim().is_empty())
        .collect();
    let users = avatars::user_avatars(&state, query.platform, &ids).await?;
    cached(
        &headers,
        &UserAvatarsResult { users },
        ReadCache::USER_AVATARS,
    )
}

/// Every cyex deck badge.
///
/// The same for everyone. Cache it with `If-None-Match`, and read it again when someone shows a
/// `badge_id` you don't know. Changes on cyex.app show here within about 5 minutes.
#[utoipa::path(
    get,
    path = "/v1/deck/badges",
    tag = "deck",
    responses(
        (status = 200, body = DeckBadgeCatalog),
        (status = 304, description = "Not modified."),
        (status = 503, description = "`unavailable`: not read from cyex deck yet. See `Retry-After`.", body = ErrorBody)
    )
)]
async fn get_deck_badges(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    shared_read(
        &state,
        &headers,
        Some("deck:badges".to_owned()),
        ReadCache::DECK_BADGES,
        || async { deck_badges::catalog(&state).map(Some) },
    )
    .await
}

/// The cyex deck badges chatters show.
///
/// Up to 100 chatters with `ids`, or everyone who shows one without it. Only chatters showing a
/// badge are listed. A chat client can read the whole list once and again every few minutes with
/// `If-None-Match`, instead of asking per chatter. Changes on cyex.app show here within about 5
/// minutes.
#[utoipa::path(
    get,
    path = "/v1/deck/badges/users",
    tag = "deck",
    params(UserDeckBadgesQuery),
    responses(
        (status = 200, body = UserDeckBadgesResult),
        (status = 304, description = "Not modified."),
        (status = 400, description = "`too_many`: more than 100 IDs.", body = ErrorBody),
        (status = 503, description = "`unavailable`: not read from cyex deck yet. See `Retry-After`.", body = ErrorBody)
    )
)]
async fn get_user_deck_badges(
    State(state): State<AppState>,
    Query(query): Query<UserDeckBadgesQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let Some(ids) = query.ids else {
        return shared_read(
            &state,
            &headers,
            Some(format!("deck:users:{}", query.platform.as_str())),
            ReadCache::DECK_BADGES,
            || async {
                let users = deck_badges::everyone(&state, query.platform)?;
                Ok(Some(UserDeckBadgesResult { users }))
            },
        )
        .await;
    };
    let ids: Vec<String> = ids
        .split(',')
        .map(str::to_owned)
        .filter(|s| !s.trim().is_empty())
        .collect();
    let users = deck_badges::users(&state, query.platform, &ids)?;
    cached(
        &headers,
        &UserDeckBadgesResult { users },
        ReadCache::DECK_BADGES,
    )
}

// Shop

/// Polar's webhook for cyex.tv's own Polar account (ADR 0049). Not for clients.
///
/// The raw body is checked against the Standard Webhooks headers (`webhook-signature` is
/// HMAC-SHA256 of `"<webhook-id>.<webhook-timestamp>.<body>"`; the timestamp within 5 minutes).
/// Each event is handled once, by its `webhook-id`. `order.paid` fulfils an order,
/// `checkout.expired` fails a pending one, and `order.refunded` and succeeded `refund.*` events
/// take the cosmetics back. Other events are acknowledged and ignored.
#[utoipa::path(
    post,
    path = "/v1/shop/polar/webhook",
    tag = "shop",
    request_body(content = String, content_type = "application/json", description = "A Polar event."),
    params(
        ("webhook-id" = String, Header, description = "The event's ID."),
        ("webhook-timestamp" = String, Header, description = "Unix seconds."),
        ("webhook-signature" = String, Header, description = "`v1,<base64>`, several separated by spaces.")
    ),
    responses(
        (status = 200, description = "Processed, already seen, or ignored."),
        (status = 400, description = "`bad_payload`.", body = ErrorBody),
        (status = 401, description = "`bad_signature` or `stale_signature`.", body = ErrorBody),
        (status = 503, description = "`unavailable`: the webhook secret isn't set.", body = ErrorBody)
    )
)]
async fn polar_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> ApiResult<Response> {
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let signed = crate::polar::WebhookHeaders {
        id: get("webhook-id"),
        timestamp: get("webhook-timestamp"),
        signature: get("webhook-signature"),
    };
    shop::polar_webhook(&state, signed, &body).await?;
    Ok(([(CONTENT_TYPE, "application/json")], r#"{"ok":true}"#).into_response())
}

/// Stripe's webhook for cyex.tv's own Stripe account (ADR 0104). Not for clients.
///
/// The raw body is checked against `Stripe-Signature` (HMAC-SHA256 of `"<t>.<body>"`; the
/// timestamp within 5 minutes). Each event is handled once, by its ID. Finished checkouts and
/// paid invoices give what was bought, an expired checkout fails a pending order, and refunds and
/// lost disputes take it back. Other events are acknowledged and ignored.
#[utoipa::path(
    post,
    path = "/v1/shop/stripe/webhook",
    tag = "shop",
    request_body(content = String, content_type = "application/json", description = "A Stripe event."),
    params(
        ("stripe-signature" = String, Header, description = "`t=<unix>,v1=<hex>`.")
    ),
    responses(
        (status = 200, description = "Processed, already seen, or ignored."),
        (status = 400, description = "`bad_payload`.", body = ErrorBody),
        (status = 401, description = "`bad_signature` or `stale_signature`.", body = ErrorBody),
        (status = 502, description = "`payment_provider_error`: Stripe couldn't be asked; it sends the event again.", body = ErrorBody),
        (status = 503, description = "`unavailable`: Stripe isn't set up.", body = ErrorBody)
    )
)]
async fn stripe_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: bytes::Bytes,
) -> ApiResult<Response> {
    let signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok());
    shop::stripe_webhook(&state, signature, &body).await?;
    Ok(([(CONTENT_TYPE, "application/json")], r#"{"ok":true}"#).into_response())
}

#[cfg(test)]
mod tests {
    use axum::http::header::{AUTHORIZATION, COOKIE};

    use super::*;

    fn control(response: &Response) -> Option<&str> {
        response
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
    }

    #[test]
    fn a_public_not_found_is_cached_briefly_with_the_reads_vary() {
        let anonymous = HeaderMap::new();
        let miss = not_found(&anonymous, ReadCache::SET);
        assert_eq!(miss.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            control(&miss),
            Some("public, max-age=30, stale-while-revalidate=60")
        );
        assert_eq!(miss.headers()[VARY], "Accept-Encoding");
        // Never longer than the read itself: the channel pointer is the short one.
        let miss = not_found(&anonymous, ReadCache::CHANNEL);
        assert_eq!(
            control(&miss),
            Some("public, max-age=10, stale-while-revalidate=30")
        );
        // A long-lived read's miss is still short.
        let miss = not_found(&anonymous, ReadCache::GLOBAL_SET);
        assert_eq!(
            control(&miss),
            Some("public, max-age=30, stale-while-revalidate=60")
        );
    }

    #[test]
    fn only_recent_true_deltas_stay_in_the_read_cache() {
        let delta = |version: i64, since: i64, full: bool| cyex_tv_shared::model::SetChanges {
            id: String::new(),
            version,
            since,
            full,
            set: None,
            name: String::new(),
            added: Vec::new(),
            renamed: Vec::new(),
            updated: Vec::new(),
            removed_ids: Vec::new(),
            removed_names: Vec::new(),
        };
        // Nothing new, one change, and a client a few versions behind.
        assert!(is_kept_delta(&delta(41, 41, false)));
        assert!(is_kept_delta(&delta(42, 41, false)));
        assert!(is_kept_delta(&delta(57, 41, false)));
        // Long ago, or a resync with the whole set: built for those asking now, not kept.
        assert!(!is_kept_delta(&delta(58, 41, false)));
        assert!(!is_kept_delta(&delta(42, 41, true)));
        assert!(!is_kept_delta(&delta(41, 99_999, true)));
        assert!(!is_kept_delta(&delta(i64::MAX, i64::MIN, false)));
    }

    fn asking(pairs: &[(axum::http::HeaderName, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(name.clone(), HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    async fn bytes_of(response: Response) -> Vec<u8> {
        axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec()
    }

    fn gunzip(bytes: &[u8]) -> Vec<u8> {
        use std::io::Read;
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes)
            .read_to_end(&mut out)
            .unwrap();
        out
    }

    #[test]
    fn accept_encoding_is_read_for_gzip() {
        for yes in [
            "gzip",
            "gzip, deflate, br",
            "br;q=1.0, GZIP;q=0.5",
            "x-gzip",
            "deflate,gzip",
        ] {
            assert!(accepts_gzip(&asking(&[(ACCEPT_ENCODING, yes)])), "{yes}");
        }
        for no in [
            "",
            "identity",
            "br, deflate",
            "gzip;q=0",
            "gzip; q=0.0",
            "*",
            "gzipped",
        ] {
            assert!(!accepts_gzip(&asking(&[(ACCEPT_ENCODING, no)])), "{no}");
        }
        assert!(!accepts_gzip(&HeaderMap::new()));
    }

    #[tokio::test]
    async fn a_cached_read_is_sent_gzipped_or_plain_with_one_etag() {
        let set: Vec<serde_json::Value> = (0..200)
            .map(|n| serde_json::json!({ "id": n.to_string(), "name": format!("wave{n}") }))
            .collect();
        let body = built(&set).unwrap();
        let json = serde_json::to_vec(&set).unwrap();
        assert!(json.len() > read_cache::GZIP_MIN_BYTES);
        let etag = body.etag.clone();
        let negotiated = Encoding::Negotiated;

        // Without `Accept-Encoding`: the JSON as it is.
        let plain = respond(&HeaderMap::new(), &body, ReadCache::SET, negotiated).unwrap();
        assert_eq!(plain.status(), StatusCode::OK);
        assert!(!plain.headers().contains_key(CONTENT_ENCODING));
        assert_eq!(plain.headers()[ETAG], etag.as_str());
        assert_eq!(plain.headers()[VARY], "Accept-Encoding");
        assert_eq!(bytes_of(plain).await, json);

        // With gzip accepted: the same answer, gzipped, under its own `ETag`.
        let accepts = asking(&[(ACCEPT_ENCODING, "gzip, br")]);
        let packed = respond(&accepts, &body, ReadCache::SET, negotiated).unwrap();
        assert_eq!(packed.status(), StatusCode::OK);
        assert_eq!(packed.headers()[CONTENT_ENCODING], "gzip");
        assert_eq!(packed.headers()[CONTENT_TYPE], "application/json");
        let gz = gzip_etag(&etag);
        assert_ne!(gz, etag);
        assert_eq!(packed.headers()[ETAG], gz.as_str());
        assert_eq!(packed.headers()[VARY], "Accept-Encoding");
        assert_eq!(
            packed.headers()[CACHE_CONTROL],
            "public, max-age=30, stale-while-revalidate=60, stale-if-error=600"
        );
        let sent = bytes_of(packed).await;
        assert!(
            sent.len() < json.len() / 2,
            "{} of {}",
            sent.len(),
            json.len()
        );
        assert_eq!(gunzip(&sent), json);

        // `304` for either tag, as given or weak, answered with the tag of the encoding sent.
        for tag in [
            etag.clone(),
            gz.clone(),
            format!("W/{etag}"),
            format!("W/{gz}"),
            format!("\"other\", {etag}"),
            format!("\"other\", {gz}"),
        ] {
            for accept in [None, Some("gzip")] {
                let mut headers = asking(&[(IF_NONE_MATCH, tag.as_str())]);
                if let Some(accept) = accept {
                    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static(accept));
                }
                let fresh = respond(&headers, &body, ReadCache::SET, negotiated).unwrap();
                assert_eq!(fresh.status(), StatusCode::NOT_MODIFIED, "{tag} {accept:?}");
                let sent = if accept.is_some() { &gz } else { &etag };
                assert_eq!(fresh.headers()[ETAG], sent.as_str());
                assert_eq!(fresh.headers()[VARY], "Accept-Encoding");
                assert!(!fresh.headers().contains_key(CONTENT_ENCODING));
                assert!(bytes_of(fresh).await.is_empty());
            }
        }
        // Another tag: the body again, in the form asked for.
        let mut stale = asking(&[(IF_NONE_MATCH, "\"other\"")]);
        stale.insert(ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
        let again = respond(&stale, &body, ReadCache::SET, negotiated).unwrap();
        assert_eq!(again.status(), StatusCode::OK);
        assert_eq!(gunzip(&bytes_of(again).await), json);
    }

    #[tokio::test]
    async fn small_and_uncached_answers_are_sent_as_they_are() {
        let accepts = asking(&[(ACCEPT_ENCODING, "gzip")]);
        // A small body isn't worth it.
        let small = built(&serde_json::json!({ "active_set_id": "1" })).unwrap();
        let sent = respond(&accepts, &small, ReadCache::CHANNEL, Encoding::Negotiated).unwrap();
        assert!(!sent.headers().contains_key(CONTENT_ENCODING));
        assert_eq!(bytes_of(sent).await, br#"{"active_set_id":"1"}"#);
        // An answer built for one request is never compressed here.
        let big = vec!["wave"; 1000];
        let sent = cached(&accepts, &big, ReadCache::SET).unwrap();
        assert!(!sent.headers().contains_key(CONTENT_ENCODING));
        assert_eq!(sent.headers()[VARY], "Accept-Encoding");
        assert_eq!(bytes_of(sent).await, serde_json::to_vec(&big).unwrap());
    }

    #[test]
    fn a_not_found_that_depends_on_the_caller_is_not_marked() {
        // Reads that are the same for everyone stay public whoever asks, as their 200 does.
        let mut signed_in = HeaderMap::new();
        signed_in.insert(COOKIE, HeaderValue::from_static("session=x"));
        assert!(control(&not_found(&signed_in, ReadCache::SET)).is_some());
        // The sub age depends on who asks: nothing for a shared cache to keep.
        for name in [COOKIE, AUTHORIZATION] {
            let mut headers = HeaderMap::new();
            headers.insert(name, HeaderValue::from_static("x"));
            let miss = not_found(&headers, ReadCache::SUBSCRIPTION_AGE);
            assert_eq!(miss.status(), StatusCode::NOT_FOUND);
            assert_eq!(control(&miss), None);
            assert!(!miss.headers().contains_key(VARY));
        }
        let miss = not_found(&HeaderMap::new(), ReadCache::SUBSCRIPTION_AGE);
        assert_eq!(
            control(&miss),
            Some("public, max-age=30, stale-while-revalidate=60")
        );
        assert_eq!(
            miss.headers()[VARY],
            "Accept-Encoding, Cookie, Authorization"
        );
    }
}
