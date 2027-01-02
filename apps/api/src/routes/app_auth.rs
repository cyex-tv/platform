//! App sign-in (ADR 0021): `/v1/auth/app/*`, the authorization code flow with PKCE and a loopback
//! redirect for desktop apps such as cyex deck, and the device authorization grant (RFC 8628) for
//! the apps developers register (ADR 0083). The logic is in `cyex_tv_auth::app`. Every route here
//! is under the sign-in limit (`/v1/auth/*`, 30 a minute per IP), but for the token endpoint, which
//! has its own (60 a minute per IP).

use axum::Json;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::header::{CACHE_CONTROL, LOCATION, PRAGMA, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use cyex_tv_auth::app::{
    self, AppAuthError, Authorize, AuthorizeRequest, Client, DeviceAuthorization, TokenRequest,
};
use cyex_tv_shared::error::{ApiError, ApiResult, ErrorBody};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::{AppState, MaybeCaller};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(authorize))
        .routes(routes!(get_client))
        .routes(routes!(consent))
        .routes(routes!(token))
        .routes(routes!(revoke))
        .routes(routes!(device))
        .routes(routes!(device_lookup))
        .routes(routes!(device_approve))
}

/// The authorize request (RFC 6749 4.1.1, RFC 7636 4.3).
#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuthorizeQuery {
    /// `code`.
    pub response_type: Option<String>,
    /// `cyex-deck`, or a registered app's `cyex_app_…`.
    pub client_id: Option<String>,
    /// `http://127.0.0.1:<port><path>` or `http://[::1]:<port><path>`, any port, with the app's
    /// registered path (`/callback` for cyex deck); or exactly one of a registered app's https
    /// redirects (sign-in from a website, ADR 0083).
    pub redirect_uri: Option<String>,
    /// The S256 challenge: base64url(sha256(verifier)), 43 characters.
    pub code_challenge: Option<String>,
    /// `S256` (`plain` is refused).
    pub code_challenge_method: Option<String>,
    /// Echoed back to the redirect; 1 to 512 characters.
    pub state: Option<String>,
}

impl AuthorizeQuery {
    fn as_request(&self) -> AuthorizeRequest<'_> {
        AuthorizeRequest {
            response_type: self.response_type.as_deref(),
            client_id: self.client_id.as_deref(),
            redirect_uri: self.redirect_uri.as_deref(),
            code_challenge: self.code_challenge.as_deref(),
            code_challenge_method: self.code_challenge_method.as_deref(),
            state: self.state.as_deref(),
        }
    }
}

fn api_error(err: AppAuthError) -> ApiError {
    if let AppAuthError::Auth(inner) = err {
        return inner.into();
    }
    let status = match err {
        AppAuthError::NeedsSiteSession => StatusCode::UNAUTHORIZED,
        AppAuthError::DeviceCodeInvalid => StatusCode::NOT_FOUND,
        AppAuthError::TooManyCodeAttempts => StatusCode::TOO_MANY_REQUESTS,
        _ => StatusCode::BAD_REQUEST,
    };
    ApiError::new(status, err.api_code(), err.message())
}

fn see_other(location: &str) -> ApiResult<Response> {
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    headers.insert(
        LOCATION,
        HeaderValue::from_str(location).map_err(|_| ApiError::internal())?,
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// Start an app sign-in (open this in the browser).
///
/// Checks the client and the `redirect_uri` (loopback, or a registered https redirect matched
/// exactly), then sends the browser to the cyex.tv
/// consent page, where the user signs in with Twitch or Kick if needed and allows or denies.
/// A bad client or redirect answers 400 here and is never redirected to; other mistakes go back
/// to a loopback redirect as `error=invalid_request` with `state`, and answer 400 for an https one.
#[utoipa::path(
    get,
    path = "/v1/auth/app/authorize",
    tag = "auth",
    params(AuthorizeQuery),
    responses(
        (status = 303, description = "Redirect to the consent page on cyex.tv, or back to `redirect_uri` with `error=invalid_request`."),
        (status = 400, description = "`unknown_client` or `bad_redirect_uri`.", body = ErrorBody),
        (status = 429, description = "`rate_limited`.", body = ErrorBody)
    )
)]
async fn authorize(
    State(state): State<AppState>,
    Query(query): Query<AuthorizeQuery>,
) -> ApiResult<Response> {
    match state
        .auth
        .app_authorize(&state.db, &query.as_request())
        .await
        .map_err(api_error)?
    {
        Authorize::Consent(location) | Authorize::Back(location) => see_other(&location),
    }
}

/// An app and what it asks for, for the consent and activate pages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppClientInfo {
    pub client_id: String,
    pub name: String,
    pub scopes: Vec<AppScopeInfo>,
    /// Made by cyex.tv (cyex deck). `false` for an app a developer registered (ADR 0083).
    pub built_in: bool,
    /// It can do what its scopes say and nothing else. `false` for every other app, which can also
    /// read public data and your own sets, emotes, channels and cosmetics.
    pub only_scopes: bool,
    /// Who registered the app, as they go by on cyex.tv; `null` for a built-in app.
    pub owner_name: Option<String>,
    pub description: Option<String>,
    /// An `https://` URL.
    pub homepage: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AppScopeInfo {
    pub id: String,
    /// For people: "Manage emotes in sets you can edit".
    pub description: String,
}

fn scope_info(s: &app::Scope) -> AppScopeInfo {
    AppScopeInfo {
        id: s.id.to_owned(),
        description: s.description.to_owned(),
    }
}

fn client_info(client: &Client) -> AppClientInfo {
    AppClientInfo {
        client_id: client.id.clone(),
        name: client.name.clone(),
        scopes: client.scopes.iter().map(|s| scope_info(s)).collect(),
        built_in: client.built_in,
        only_scopes: client.only_scopes,
        owner_name: client.owner_name.clone(),
        description: client.description.clone(),
        homepage: client.homepage.clone(),
    }
}

fn unknown_client() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "unknown_client",
        "Unknown client_id.",
    )
}

/// An app: its name, who made it and its scopes, for the consent page.
#[utoipa::path(
    get,
    path = "/v1/auth/app/clients/{client_id}",
    tag = "auth",
    params(("client_id" = String, Path, description = "`cyex-deck`, or a registered app's `cyex_app_…`.")),
    responses(
        (status = 200, description = "App details.", body = AppClientInfo),
        (status = 404, description = "`unknown_client`.", body = ErrorBody)
    )
)]
async fn get_client(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<AppClientInfo>> {
    let mut conn = state
        .db
        .acquire()
        .await
        .map_err(crate::errors::sqlx_error)?;
    let client = app::find_client(&mut conn, &id)
        .await
        .map_err(crate::errors::db_error)?
        .ok_or_else(unknown_client)?;
    Ok(Json(client_info(&client)))
}

/// The consent page's answer.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConsentBody {
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub state: Option<String>,
    /// The IDs of the scopes the page showed. Only these are given, also when the app has more by
    /// now. Needed to allow a registered app or the cyex.tv extension.
    pub scopes: Option<Vec<String>>,
    /// `true` for Allow, `false` for Deny.
    pub allow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConsentAnswer {
    /// Where to send the browser: the app's loopback address with `code` and `state`, or with
    /// `error=access_denied`.
    pub location: String,
}

/// Allow or deny an app (the consent page).
///
/// Site cookie only, from `https://cyex.tv` (`Origin`); an app token can't consent. Every field of
/// the authorize request is checked again.
#[utoipa::path(
    post,
    path = "/v1/auth/app/consent",
    tag = "auth",
    request_body = ConsentBody,
    responses(
        (status = 200, description = "Redirect location for the browser.", body = ConsentAnswer),
        (status = 400, description = "`unknown_client` or `bad_redirect_uri`.", body = ErrorBody),
        (status = 401, description = "`signed_out`: no site session.", body = ErrorBody),
        (status = 403, description = "`bad_origin`.", body = ErrorBody)
    )
)]
async fn consent(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Json(body): Json<ConsentBody>,
) -> ApiResult<Response> {
    let req = AuthorizeRequest {
        response_type: Some("code"),
        client_id: body.client_id.as_deref(),
        redirect_uri: body.redirect_uri.as_deref(),
        code_challenge: body.code_challenge.as_deref(),
        code_challenge_method: body.code_challenge_method.as_deref(),
        state: body.state.as_deref(),
    };
    let location = state
        .auth
        .app_consent(
            &state.db,
            caller.as_ref(),
            &req,
            body.scopes.as_deref(),
            body.allow,
        )
        .await
        .map_err(api_error)?;
    let mut response = Json(ConsentAnswer { location }).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// The token request (RFC 6749 4.1.3 and 6, RFC 8628 3.4), `application/x-www-form-urlencoded`.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct TokenForm {
    /// `authorization_code`, `refresh_token` or `urn:ietf:params:oauth:grant-type:device_code`.
    pub grant_type: Option<String>,
    /// `cyex-deck`, or a registered app's `cyex_app_…`.
    pub client_id: Option<String>,
    /// With `authorization_code`.
    pub code: Option<String>,
    /// With `authorization_code`: the PKCE verifier.
    pub code_verifier: Option<String>,
    /// With `authorization_code`: the same `redirect_uri` as at authorize.
    pub redirect_uri: Option<String>,
    /// With `refresh_token`.
    pub refresh_token: Option<String>,
    /// With the device code grant: the `device_code` from `POST /v1/auth/app/device`.
    pub device_code: Option<String>,
}

/// A token answer (RFC 6749 5.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TokenAnswer {
    /// Send as `Authorization: Bearer <access_token>`.
    pub access_token: String,
    /// `Bearer`.
    pub token_type: String,
    /// Seconds: 3600 (86400 for the cyex.tv extension).
    pub expires_in: i64,
    /// Single use: each refresh answers a new one. Presenting a used one signs the session out.
    pub refresh_token: String,
    /// Space-separated, such as `sets.emotes cosmetics.select`.
    pub scope: String,
}

/// An OAuth error answer (RFC 6749 5.2); `message` repeats the description, as elsewhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct OAuthErrorBody {
    /// `invalid_request`, `invalid_client`, `invalid_grant`, `unsupported_grant_type`,
    /// `unauthorized_client`, `invalid_scope`, `server_error` (or `rate_limited`); while polling
    /// with a device code also `authorization_pending`, `slow_down`, `access_denied` and
    /// `expired_token` (RFC 8628 3.5).
    pub error: String,
    pub error_description: String,
    pub message: String,
}

fn no_store(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

fn oauth_error(err: &AppAuthError) -> Response {
    let status = match err {
        AppAuthError::UnknownClient => StatusCode::UNAUTHORIZED,
        AppAuthError::Auth(cyex_tv_auth::AuthError::Db(inner)) => {
            tracing::error!(error = %inner, "app token database error");
            StatusCode::INTERNAL_SERVER_ERROR
        }
        _ => StatusCode::BAD_REQUEST,
    };
    let message = err.message();
    no_store(
        (
            status,
            Json(OAuthErrorBody {
                error: err.oauth_code().to_owned(),
                error_description: message.clone(),
                message,
            }),
        )
            .into_response(),
    )
}

/// Trade a code for tokens, poll with a device code, or refresh.
///
/// `grant_type=authorization_code` with `code`, `code_verifier`, `redirect_uri` and `client_id`;
/// `grant_type=urn:ietf:params:oauth:grant-type:device_code` with `device_code` and `client_id`
/// (RFC 8628: `authorization_pending` until the person answers, `slow_down` when polled sooner than
/// the interval, which then grows by 5 seconds); or `grant_type=refresh_token` with
/// `refresh_token` and `client_id`. No client secret: the app is a public client. A code works
/// once, within 2 minutes; a wrong verifier uses it up. A device code works once, within 10
/// minutes. A refresh token works once; presenting a used one signs the session out.
#[utoipa::path(
    post,
    path = "/v1/auth/app/token",
    tag = "auth",
    request_body(content = TokenForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "Tokens.", body = TokenAnswer),
        (status = 400, description = "`invalid_request`, `invalid_grant`, `unsupported_grant_type`, `unauthorized_client`, or while polling `authorization_pending`, `slow_down`, `access_denied`, `expired_token`.", body = OAuthErrorBody),
        (status = 401, description = "`invalid_client`: unknown `client_id`.", body = OAuthErrorBody),
        (status = 429, description = "`rate_limited`.", body = ErrorBody)
    )
)]
async fn token(
    State(state): State<AppState>,
    headers: HeaderMap,
    form: Result<Form<TokenForm>, FormRejection>,
) -> Response {
    let Ok(Form(form)) = form else {
        return oauth_error(&AppAuthError::InvalidRequest(
            "Send the token request as application/x-www-form-urlencoded.",
        ));
    };
    let req = TokenRequest {
        grant_type: form.grant_type.as_deref(),
        client_id: form.client_id.as_deref(),
        code: form.code.as_deref(),
        code_verifier: form.code_verifier.as_deref(),
        redirect_uri: form.redirect_uri.as_deref(),
        refresh_token: form.refresh_token.as_deref(),
        device_code: form.device_code.as_deref(),
        user_agent: headers.get(USER_AGENT).and_then(|v| v.to_str().ok()),
    };
    match state.auth.app_token(&state.db, &req).await {
        Ok(tokens) => {
            // A new sign-in (not a refresh): the deck's first one fires its campaign rules.
            if matches!(
                req.grant_type,
                Some("authorization_code" | app::DEVICE_GRANT)
            ) && let Some(client) = req.client_id
            {
                state
                    .app_usage
                    .count(client, crate::app_usage::Metric::SignIn);
                crate::campaign_rules::after_app_sign_in(&state, tokens.session_id, client).await;
            }
            no_store(
                Json(TokenAnswer {
                    access_token: tokens.access_token,
                    token_type: "Bearer".to_owned(),
                    expires_in: tokens.expires_in,
                    refresh_token: tokens.refresh_token,
                    scope: tokens.scope,
                })
                .into_response(),
            )
        }
        Err(err) => oauth_error(&err),
    }
}

/// The revoke request (RFC 7009).
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct RevokeForm {
    /// An access or refresh token of the session to sign out.
    pub token: Option<String>,
    pub token_type_hint: Option<String>,
    pub client_id: Option<String>,
}

/// Sign an app out by one of its tokens (RFC 7009).
///
/// Ends the app session the access or refresh token belongs to, refresh tokens included. Answers
/// 200 whether or not the token was known. `POST /v1/auth/logout` with the Bearer token does the
/// same while the access token is still good.
#[utoipa::path(
    post,
    path = "/v1/auth/app/revoke",
    tag = "auth",
    request_body(content = RevokeForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "Signed out (or already signed out)."),
        (status = 400, description = "`invalid_request`: no form.", body = OAuthErrorBody)
    )
)]
async fn revoke(
    State(state): State<AppState>,
    form: Result<Form<RevokeForm>, FormRejection>,
) -> Response {
    let Ok(Form(form)) = form else {
        return oauth_error(&AppAuthError::InvalidRequest(
            "Send the revoke request as application/x-www-form-urlencoded.",
        ));
    };
    match state
        .auth
        .app_revoke(&state.db, form.token.as_deref().unwrap_or_default())
        .await
    {
        Ok(()) => no_store(StatusCode::OK.into_response()),
        Err(err) => oauth_error(&err),
    }
}

/// The device authorization request (RFC 8628 3.1), `application/x-www-form-urlencoded`.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct DeviceForm {
    /// A registered app's `cyex_app_…` with device sign-in on.
    pub client_id: Option<String>,
    /// Space-separated, some of the app's scopes; all of them when left out.
    pub scope: Option<String>,
}

/// The device authorization answer (RFC 8628 3.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DeviceAnswer {
    /// Poll `POST /v1/auth/app/token` with it. Keep it to yourself.
    pub device_code: String,
    /// Show it to the person: `BCDF-GHJK`.
    pub user_code: String,
    /// Where the person enters the code: `https://cyex.tv/activate`.
    pub verification_uri: String,
    /// The same, with the code filled in (for a link or a QR code).
    pub verification_uri_complete: String,
    /// Seconds the codes last: 600.
    pub expires_in: i64,
    /// Seconds to wait between polls: 5.
    pub interval: i32,
}

impl From<DeviceAuthorization> for DeviceAnswer {
    fn from(d: DeviceAuthorization) -> Self {
        Self {
            device_code: d.device_code,
            user_code: d.user_code,
            verification_uri: d.verification_uri,
            verification_uri_complete: d.verification_uri_complete,
            expires_in: d.expires_in,
            interval: d.interval,
        }
    }
}

/// Start a device sign-in (RFC 8628).
///
/// For apps without a browser of their own at hand: answers a device code to poll the token
/// endpoint with, and a short user code for the person to enter at `verification_uri`. No client
/// secret. Only apps with device sign-in on (`unauthorized_client` otherwise).
#[utoipa::path(
    post,
    path = "/v1/auth/app/device",
    tag = "auth",
    request_body(content = DeviceForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "The codes.", body = DeviceAnswer),
        (status = 400, description = "`invalid_request`, `invalid_scope` or `unauthorized_client`.", body = OAuthErrorBody),
        (status = 401, description = "`invalid_client`: unknown `client_id`.", body = OAuthErrorBody),
        (status = 429, description = "`rate_limited`.", body = ErrorBody)
    )
)]
async fn device(
    State(state): State<AppState>,
    form: Result<Form<DeviceForm>, FormRejection>,
) -> Response {
    let Ok(Form(form)) = form else {
        return oauth_error(&AppAuthError::InvalidRequest(
            "Send the device request as application/x-www-form-urlencoded.",
        ));
    };
    match state
        .auth
        .app_device(&state.db, form.client_id.as_deref(), form.scope.as_deref())
        .await
    {
        Ok(answer) => no_store(Json(DeviceAnswer::from(answer)).into_response()),
        Err(err) => oauth_error(&err),
    }
}

/// The code the person typed on the activate page.
#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DeviceLookupQuery {
    /// `BCDF-GHJK`, any case, with or without the dash.
    pub user_code: Option<String>,
}

/// What the activate page shows before Allow and Deny.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DevicePromptInfo {
    /// `BCDF-GHJK`.
    pub user_code: String,
    pub client: AppClientInfo,
    /// What the device asked for: some or all of the app's scopes.
    pub scopes: Vec<AppScopeInfo>,
}

/// The activate page's own calls take the site cookie from the site only: `Origin` must be
/// cyex.tv even on this read, so another site can't probe codes with the person's cookie.
fn site_origin(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    if cyex_tv_auth::origin::is_allowed(state.auth.config(), headers) {
        Ok(())
    } else {
        Err(cyex_tv_auth::AuthError::BadOrigin.into())
    }
}

/// Look up a device code (the activate page).
///
/// Site cookie only, from `https://cyex.tv` (`Origin`). Answers the app and the scopes the device
/// asked for. Unknown, expired and already answered codes all answer `device_code_invalid`; 10
/// of those within 10 minutes and the account gets `too_many_code_attempts` until they age out.
#[utoipa::path(
    get,
    path = "/v1/auth/app/device/lookup",
    tag = "auth",
    params(DeviceLookupQuery),
    responses(
        (status = 200, description = "The app and what it asks for.", body = DevicePromptInfo),
        (status = 400, description = "`bad_request`: not a code.", body = ErrorBody),
        (status = 401, description = "`signed_out`: no site session.", body = ErrorBody),
        (status = 403, description = "`bad_origin`.", body = ErrorBody),
        (status = 404, description = "`device_code_invalid`.", body = ErrorBody),
        (status = 429, description = "`too_many_code_attempts` or `rate_limited`.", body = ErrorBody)
    )
)]
async fn device_lookup(
    State(state): State<AppState>,
    headers: HeaderMap,
    MaybeCaller(caller): MaybeCaller,
    Query(query): Query<DeviceLookupQuery>,
) -> ApiResult<Response> {
    site_origin(&state, &headers)?;
    let prompt = state
        .auth
        .app_device_lookup(
            &state.db,
            caller.as_ref(),
            query.user_code.as_deref().unwrap_or_default(),
        )
        .await
        .map_err(api_error)?;
    Ok(no_store(
        Json(DevicePromptInfo {
            user_code: prompt.user_code,
            client: client_info(&prompt.client),
            scopes: prompt.scopes.iter().map(|s| scope_info(s)).collect(),
        })
        .into_response(),
    ))
}

/// The activate page's answer.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceApproveBody {
    /// `BCDF-GHJK`, any case, with or without the dash.
    pub user_code: String,
    /// The IDs of the scopes the page showed. Only these are given, also when the app has more by
    /// now. Needed to allow a registered app or the cyex.tv extension.
    pub scopes: Option<Vec<String>>,
    /// `true` for Allow, `false` for Deny.
    pub allow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceApproveAnswer {
    pub allowed: bool,
    /// The app, for "You can go back to …".
    pub client_name: String,
}

/// Allow or deny a device sign-in (the activate page).
///
/// Site cookie only, from `https://cyex.tv` (`Origin`); an app token can't answer. The device
/// hears the answer on its next poll.
#[utoipa::path(
    post,
    path = "/v1/auth/app/device/approve",
    tag = "auth",
    request_body = DeviceApproveBody,
    responses(
        (status = 200, description = "Answered.", body = DeviceApproveAnswer),
        (status = 400, description = "`bad_request`: not a code.", body = ErrorBody),
        (status = 401, description = "`signed_out`: no site session.", body = ErrorBody),
        (status = 403, description = "`bad_origin`.", body = ErrorBody),
        (status = 404, description = "`device_code_invalid`.", body = ErrorBody),
        (status = 429, description = "`too_many_code_attempts` or `rate_limited`.", body = ErrorBody)
    )
)]
async fn device_approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    MaybeCaller(caller): MaybeCaller,
    Json(body): Json<DeviceApproveBody>,
) -> ApiResult<Response> {
    // `caller` already refused a cookie write from elsewhere; this covers a request without one.
    site_origin(&state, &headers)?;
    let client = state
        .auth
        .app_device_answer(
            &state.db,
            caller.as_ref(),
            &body.user_code,
            body.scopes.as_deref(),
            body.allow,
        )
        .await
        .map_err(api_error)?;
    Ok(no_store(
        Json(DeviceApproveAnswer {
            allowed: body.allow,
            client_name: client.name,
        })
        .into_response(),
    ))
}
