//! Twitch, Kick and Discord: where their OAuth endpoints are, and what their answers look like
//! (ADR 0009, `docs/research/kick-api.md`).

use std::time::{Duration, Instant};

use cyex_tv_shared::model::Platform;
use cyex_tv_shared::text;
use serde::Deserialize;
use tokio::sync::Mutex;
use url::Url;

use crate::config::ClientCreds;
use crate::error::AuthError;

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub authorize: Url,
    pub token: Url,
    pub user: Url,
    pub revoke: Url,
}

fn fixed(url: &str) -> Url {
    // These are constants; a typo is caught by the tests below.
    Url::parse(url).expect("a valid built-in URL")
}

impl Endpoints {
    pub fn twitch() -> Self {
        Self {
            authorize: fixed("https://id.twitch.tv/oauth2/authorize"),
            token: fixed("https://id.twitch.tv/oauth2/token"),
            user: fixed("https://api.twitch.tv/helix/users"),
            revoke: fixed("https://id.twitch.tv/oauth2/revoke"),
        }
    }

    pub fn kick() -> Self {
        Self {
            authorize: fixed("https://id.kick.com/oauth/authorize"),
            token: fixed("https://id.kick.com/oauth/token"),
            user: fixed("https://api.kick.com/public/v1/users"),
            revoke: fixed("https://id.kick.com/oauth/revoke"),
        }
    }

    pub fn discord() -> Self {
        Self {
            authorize: fixed("https://discord.com/oauth2/authorize"),
            token: fixed("https://discord.com/api/oauth2/token"),
            user: fixed("https://discord.com/api/users/@me"),
            revoke: fixed("https://discord.com/api/oauth2/token/revoke"),
        }
    }

    /// The same paths under another base, for tests against a local fixture server.
    pub fn at(base: &Url, platform: Platform) -> Self {
        let real = match platform {
            Platform::Twitch => Self::twitch(),
            Platform::Kick => Self::kick(),
            Platform::Discord => Self::discord(),
        };
        let moved = |url: &Url| {
            let mut out = base.clone();
            out.set_path(&format!("/{platform}{}", url.path()));
            out
        };
        Self {
            authorize: moved(&real.authorize),
            token: moved(&real.token),
            user: moved(&real.user),
            revoke: moved(&real.revoke),
        }
    }
}

/// What a platform says about the user who signed in, checked before it reaches the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformUser {
    pub id: String,
    pub login: String,
    pub display_name: String,
    pub avatar: Option<String>,
}

pub struct Provider {
    pub platform: Platform,
    creds: ClientCreds,
    endpoints: Endpoints,
    /// The app's own token ([`Provider::user_by_id`]) and when to ask for the next one.
    app_token: Mutex<Option<(String, Instant)>>,
}

/// How long a platform gets to answer one request.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// The longest an app token is used, whatever the platform says it lives.
const APP_TOKEN_MAX: Duration = Duration::from_secs(24 * 3600);
/// How long before its end an app token is replaced.
const APP_TOKEN_MARGIN: Duration = Duration::from_secs(300);

impl Provider {
    pub fn new(platform: Platform, creds: ClientCreds, endpoints: Endpoints) -> Self {
        Self {
            platform,
            creds,
            endpoints,
            app_token: Mutex::new(None),
        }
    }

    /// Kick requires PKCE S256 and Discord takes it. Twitch doesn't document it, so it gets
    /// `state` only.
    pub fn uses_pkce(&self) -> bool {
        matches!(self.platform, Platform::Kick | Platform::Discord)
    }

    fn scope(&self) -> &'static str {
        match self.platform {
            // Identity only: `helix/users` needs no scope for the caller's own public profile.
            Platform::Twitch => "",
            Platform::Kick => "user:read",
            // Identity only: the user's ID, name and picture. No email, no servers.
            Platform::Discord => "identify",
        }
    }

    /// The platform's consent page. For a `link` Twitch and Discord ask again even when they were
    /// allowed before, so nobody's account is linked without them seeing which one it is.
    pub fn authorize_url(
        &self,
        redirect_uri: &str,
        state: &str,
        challenge: Option<&str>,
        link: bool,
    ) -> Url {
        let mut url = self.endpoints.authorize.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &self.creds.client_id)
                .append_pair("redirect_uri", redirect_uri)
                .append_pair("scope", self.scope())
                .append_pair("state", state);
            if let Some(challenge) = challenge {
                query
                    .append_pair("code_challenge", challenge)
                    .append_pair("code_challenge_method", "S256");
            }
            match self.platform {
                Platform::Twitch if link => query.append_pair("force_verify", "true"),
                Platform::Discord if link => query.append_pair("prompt", "consent"),
                _ => &mut query,
            };
        }
        url
    }

    /// Trades the code for an access token.
    pub async fn exchange(
        &self,
        http: &reqwest::Client,
        code: &str,
        verifier: Option<&str>,
        redirect_uri: &str,
    ) -> Result<String, AuthError> {
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
        ];
        if let Some(verifier) = verifier {
            form.push(("code_verifier", verifier));
        }
        let body = self.token(http, form).await?;
        access_token(&body)
            .map_err(|why| AuthError::Platform(format!("{} token answer: {why}", self.platform)))
    }

    /// Asks the token endpoint, as this client, for what `form` says. The answer's body.
    async fn token<'a>(
        &'a self,
        http: &reqwest::Client,
        mut form: Vec<(&'a str, &'a str)>,
    ) -> Result<Vec<u8>, AuthError> {
        form.push(("client_id", self.creds.client_id.as_str()));
        form.push(("client_secret", self.creds.client_secret.as_str()));
        let mut answer = self
            .send(http.post(self.endpoints.token.clone()).form(&form), "token")
            .await?;
        // Kick documents the client credentials as form fields, but its token endpoint has been
        // reported to refuse them with a bare 401 and take HTTP Basic instead
        // (KickEngineering/KickDevDocs#428, #446). A refused client authentication doesn't spend
        // the code, so one retry with Basic is safe. Twitch and Discord are unchanged.
        if self.platform == Platform::Kick && answer.status == reqwest::StatusCode::UNAUTHORIZED {
            tracing::warn!(
                detail = %answer.refusal(self.platform, "token"),
                "kick refused the form client credentials; retrying with HTTP Basic"
            );
            form.retain(|(key, _)| *key != "client_id" && *key != "client_secret");
            let request = http
                .post(self.endpoints.token.clone())
                .basic_auth(&self.creds.client_id, Some(&self.creds.client_secret))
                .form(&form);
            answer = self.send(request, "token").await?;
        }
        answer.ok(self.platform, "token")
    }

    /// A token for the app itself (`client_credentials`), kept until it runs out. It reads public
    /// data only and is nobody's.
    async fn app_token(&self, http: &reqwest::Client) -> Result<String, AuthError> {
        let mut kept = self.app_token.lock().await;
        if let Some((token, until)) = kept.as_ref()
            && *until > Instant::now()
        {
            return Ok(token.clone());
        }
        let body = self
            .token(http, vec![("grant_type", "client_credentials")])
            .await?;
        let token = access_token(&body)
            .map_err(|why| AuthError::Platform(format!("{} token answer: {why}", self.platform)))?;
        let lives = lives_for(&body)
            .min(APP_TOKEN_MAX)
            .saturating_sub(APP_TOKEN_MARGIN);
        *kept = Some((token.clone(), Instant::now() + lives));
        Ok(token)
    }

    /// The account with this ID as the platform has it now: a login can change hands, the ID never
    /// does. `None` when there is no such account (any more). Twitch and Kick only; nobody is
    /// looked up on Discord.
    pub async fn user_by_id(
        &self,
        http: &reqwest::Client,
        id: &str,
    ) -> Result<Option<PlatformUser>, AuthError> {
        if self.platform == Platform::Discord {
            return Err(AuthError::NotConfigured);
        }
        let token = self.app_token(http).await?;
        let answer = self
            .send(self.user_request(http, &token).query(&[("id", id)]), "user")
            .await?;
        if answer.status == reqwest::StatusCode::UNAUTHORIZED {
            // Ended early: the next call asks for a new one.
            *self.app_token.lock().await = None;
        }
        let user = self.read_user(&answer.ok(self.platform, "user")?)?;
        // An answer about someone else answers nothing.
        Ok(user.filter(|u| u.id == id))
    }

    fn user_request(&self, http: &reqwest::Client, token: &str) -> reqwest::RequestBuilder {
        let request = http.get(self.endpoints.user.clone()).bearer_auth(token);
        if self.platform == Platform::Twitch {
            request.header("Client-Id", &self.creds.client_id)
        } else {
            request
        }
    }

    /// Sends one request to the platform and reads the whole answer, whatever its status. Kick
    /// is asked for JSON explicitly; the others keep their old headers.
    async fn send(
        &self,
        mut request: reqwest::RequestBuilder,
        what: &str,
    ) -> Result<Answer, AuthError> {
        if self.platform == Platform::Kick {
            request = request.header(reqwest::header::ACCEPT, "application/json");
        }
        let response = request.send().await.map_err(|err| {
            AuthError::Platform(format!("{} {what} request: {err}", self.platform))
        })?;
        Answer::read(response, self.platform, what).await
    }

    /// Reads the signed-in user with the access token.
    pub async fn user(
        &self,
        http: &reqwest::Client,
        access_token: &str,
    ) -> Result<PlatformUser, AuthError> {
        let body = self
            .send(self.user_request(http, access_token), "user")
            .await?
            .ok(self.platform, "user")?;
        self.read_user(&body)?
            .ok_or_else(|| AuthError::Platform(format!("{} user list was empty", self.platform)))
    }

    /// The user in the user endpoint's answer, checked; `None` for an empty list.
    fn read_user(&self, body: &[u8]) -> Result<Option<PlatformUser>, AuthError> {
        let user = match self.platform {
            Platform::Twitch => {
                let body: DataList<TwitchUser> = parse(body, self.platform, "user")?;
                body.data
                    .into_iter()
                    .next()
                    .map(|u| (u.id, u.login, u.display_name, u.profile_image_url))
            }
            Platform::Kick => kick_user(body).map_err(|why| {
                AuthError::Platform(format!("{} user answer: {why}", self.platform))
            })?,
            Platform::Discord => {
                let u: DiscordUser = parse(body, self.platform, "user")?;
                // `username` is the unique handle; `global_name` is what they go by.
                let display = u.global_name.filter(|n| !n.trim().is_empty());
                let avatar = u.avatar.filter(|h| {
                    !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                });
                let avatar = avatar
                    .map(|hash| format!("https://cdn.discordapp.com/avatars/{}/{hash}.png", u.id));
                Some((
                    u.id,
                    u.username.clone(),
                    display.unwrap_or(u.username),
                    avatar,
                ))
            }
        };
        user.map(|(id, login, display_name, avatar)| {
            check_user(self.platform, id, login, display_name, avatar)
        })
        .transpose()
    }

    /// Revokes the access token. cyex.tv keeps no platform tokens (ADR 0009); this tells the
    /// platform so too. Failures are only logged.
    pub async fn revoke(&self, http: &reqwest::Client, access_token: &str) {
        let request = match self.platform {
            Platform::Twitch => http.post(self.endpoints.revoke.clone()).form(&[
                ("client_id", self.creds.client_id.as_str()),
                ("token", access_token),
            ]),
            Platform::Kick => http
                .post(self.endpoints.revoke.clone())
                .query(&[("token", access_token), ("token_hint_type", "access_token")]),
            Platform::Discord => http.post(self.endpoints.revoke.clone()).form(&[
                ("client_id", self.creds.client_id.as_str()),
                ("client_secret", self.creds.client_secret.as_str()),
                ("token", access_token),
                ("token_type_hint", "access_token"),
            ]),
        };
        match request.send().await {
            Ok(response) if response.status().is_success() => {}
            Ok(response) => {
                tracing::warn!(platform = %self.platform, status = %response.status(), "token revoke refused");
            }
            Err(err) => {
                tracing::warn!(platform = %self.platform, error = %err, "token revoke failed")
            }
        }
    }
}

#[derive(Deserialize)]
struct DataList<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
struct TwitchUser {
    id: String,
    login: String,
    display_name: String,
    profile_image_url: Option<String>,
}

#[derive(Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
}

/// A platform's whole answer to one request, kept so a refusal can be described in the log
/// (`AuthError::Platform` is logged in `error.rs`; people only see a generic message).
struct Answer {
    status: reqwest::StatusCode,
    content_type: Option<String>,
    /// Cloudflare's request ID, which Kick's developers ask for when its edge blocks a request.
    cf_ray: Option<String>,
    body: Vec<u8>,
}

impl Answer {
    async fn read(
        response: reqwest::Response,
        platform: Platform,
        what: &str,
    ) -> Result<Self, AuthError> {
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let status = response.status();
        let content_type = header("content-type");
        let cf_ray = header("cf-ray");
        let body = response
            .bytes()
            .await
            .map_err(|err| AuthError::Platform(format!("{platform} {what} body: {err}")))?;
        Ok(Self {
            status,
            content_type,
            cf_ray,
            body: body.to_vec(),
        })
    }

    /// The body of a 2xx answer, or a refusal with what the log needs to tell why.
    fn ok(self, platform: Platform, what: &str) -> Result<Vec<u8>, AuthError> {
        if self.status.is_success() {
            Ok(self.body)
        } else {
            Err(AuthError::Platform(self.refusal(platform, what)))
        }
    }

    /// The status, content type, Cloudflare ray and the first 200 characters of a non-2xx body.
    /// Error answers carry no token, so the body is safe to log.
    fn refusal(&self, platform: Platform, what: &str) -> String {
        let text = String::from_utf8_lossy(&self.body);
        let short: String = text.trim().chars().take(200).collect();
        let short = if short.is_empty() {
            "(empty body)".to_owned()
        } else {
            short
        };
        // Cloudflare's 1010 (`browser_signature_banned`) is Kick's edge refusing the client, not
        // Kick's OAuth server (KickEngineering/KickDevDocs#434, #455, #458).
        let edge = if text.contains("1010") && self.cf_ray.is_some() {
            " [blocked by the platform's Cloudflare edge]"
        } else {
            ""
        };
        format!(
            "{platform} {what} answered {} (content-type {}, cf-ray {}){edge}: {short}",
            self.status,
            self.content_type.as_deref().unwrap_or("none"),
            self.cf_ray.as_deref().unwrap_or("none"),
        )
    }
}

fn parse<T: serde::de::DeserializeOwned>(
    body: &[u8],
    platform: Platform,
    what: &str,
) -> Result<T, AuthError> {
    serde_json::from_slice(body).map_err(|err| {
        AuthError::Platform(format!(
            "{platform} {what} JSON: {err}; shape {}",
            shape_of(body)
        ))
    })
}

/// A body's JSON shape (keys and value types, never values), for the log when it doesn't parse:
/// a token answer holds tokens and Kick's user answer an email address.
fn shape_of(body: &[u8]) -> String {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(value) => shape(&value, 3),
        Err(_) => format!("not JSON ({} bytes)", body.len()),
    }
}

fn shape(value: &serde_json::Value, depth: u8) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(_) => "bool".to_owned(),
        Value::Number(_) => "number".to_owned(),
        Value::String(s) if s.is_empty() => "\"\"".to_owned(),
        Value::String(_) => "string".to_owned(),
        Value::Array(items) if depth == 0 => format!("[{}]", items.len()),
        Value::Array(items) => match items.first() {
            Some(first) => format!("[{}; {}]", shape(first, depth - 1), items.len()),
            None => "[]".to_owned(),
        },
        Value::Object(_) if depth == 0 => "{..}".to_owned(),
        Value::Object(map) => {
            let fields: Vec<String> = map
                .iter()
                .take(12)
                .map(|(k, v)| format!("{k}: {}", shape(v, depth - 1)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

/// The access token from a token answer. Read loosely: the token is required, everything else
/// (`expires_in` as a number or a string, as Kick's docs show it) is ignored.
fn access_token(body: &[u8]) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| format!("not JSON ({} bytes)", body.len()))?;
    // Some Kick answers wrap their payload in `data`; accept the token there too.
    let token = value
        .get("access_token")
        .or_else(|| value.get("data").and_then(|d| d.get("access_token")))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if token.is_empty() {
        return Err(format!("no access_token; shape {}", shape(&value, 2)));
    }
    Ok(token.to_owned())
}

/// How long a token answer says its token lives (a number or a string of seconds, wrapped in `data`
/// or not); an hour when it doesn't say.
fn lives_for(body: &[u8]) -> Duration {
    let value: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let raw = value
        .get("expires_in")
        .or_else(|| value.get("data").and_then(|d| d.get("expires_in")));
    let seconds = raw.and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()));
    Duration::from_secs(seconds.unwrap_or(3600))
}

/// The signed-in user from Kick's `GET /public/v1/users`: `{"data": [{"user_id", "name",
/// "profile_picture", "email"}], "message"}` (docs.kick.com/apis/users). Read loosely, because
/// the docs give no example and mark nothing as nullable: `user_id` as a number or a string of
/// digits, `data` as a list or a single object, `profile_picture` missing, null or empty. The
/// email is never read (docs/research/kick-api.md).
type RawUser = (String, String, String, Option<String>);

fn kick_user(body: &[u8]) -> Result<Option<RawUser>, String> {
    use serde_json::Value;
    let value: Value =
        serde_json::from_slice(body).map_err(|_| format!("not JSON ({} bytes)", body.len()))?;
    let user = match value.get("data") {
        Some(Value::Array(list)) => list.first(),
        Some(one @ Value::Object(_)) => Some(one),
        _ => return Err(format!("no data; shape {}", shape(&value, 3))),
    };
    let Some(user) = user else {
        return Ok(None);
    };
    let id = match user.get("user_id").or_else(|| user.get("id")) {
        Some(Value::Number(n)) => n.as_u64().map(|n| n.to_string()),
        Some(Value::String(s)) => Some(s.trim().to_owned()),
        _ => None,
    }
    .ok_or_else(|| format!("no user_id; shape {}", shape(&value, 3)))?;
    // Kick has no separate login; `name` is the username. Logins are matched ignoring case, so
    // it is stored as Kick sends it.
    let name = ["name", "username", "slug"]
        .iter()
        .find_map(|key| user.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("no name; shape {}", shape(&value, 3)))?
        .to_owned();
    let avatar = user
        .get("profile_picture")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned);
    Ok(Some((id, name.clone(), name, avatar)))
}

fn check_user(
    platform: Platform,
    id: String,
    login: String,
    display_name: String,
    avatar: Option<String>,
) -> Result<PlatformUser, AuthError> {
    let bad = |what: &str| AuthError::Platform(format!("{platform} sent a bad {what}"));
    // IDs and logins are public, so the rejected value goes into the log detail.
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad(&format!("user ID {id:?}")));
    }
    let login = login.trim().to_owned();
    if login.is_empty()
        || login.chars().count() > 64
        || login.chars().any(char::is_whitespace)
        || text::has_unsafe(&login, false)
    {
        return Err(bad(&format!("login {login:?}")));
    }
    // Hidden characters are stripped, not refused: the user is already signing in.
    let display_name = text::strip_hidden(display_name.trim());
    let display_name = display_name.trim();
    let display_name = if display_name.is_empty()
        || display_name.chars().count() > 64
        || display_name.chars().any(char::is_control)
    {
        login.clone()
    } else {
        display_name.to_owned()
    };
    let avatar = avatar
        .filter(|url| url.len() <= 2048 && Url::parse(url).is_ok_and(|u| u.scheme() == "https"));
    Ok(PlatformUser {
        id,
        login,
        display_name,
        avatar,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(platform: Platform) -> Provider {
        let endpoints = match platform {
            Platform::Twitch => Endpoints::twitch(),
            Platform::Kick => Endpoints::kick(),
            Platform::Discord => Endpoints::discord(),
        };
        Provider::new(
            platform,
            ClientCreds {
                client_id: "cid".to_owned(),
                client_secret: "secret".to_owned(),
            },
            endpoints,
        )
    }

    fn query(url: &Url) -> Vec<(String, String)> {
        url.query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    #[test]
    fn twitch_authorize_url_asks_for_identity_only() {
        let url =
            provider(Platform::Twitch).authorize_url("https://api.cyex.tv/cb", "st", None, false);
        assert_eq!(url.host_str(), Some("id.twitch.tv"));
        assert_eq!(url.path(), "/oauth2/authorize");
        let q = query(&url);
        assert!(q.contains(&("scope".into(), String::new())));
        assert!(q.contains(&("state".into(), "st".into())));
        assert!(q.contains(&("redirect_uri".into(), "https://api.cyex.tv/cb".into())));
        assert!(!q.iter().any(|(k, _)| k == "code_challenge"));
        assert!(!provider(Platform::Twitch).uses_pkce());
    }

    #[test]
    fn kick_authorize_url_has_pkce() {
        let kick = provider(Platform::Kick);
        assert!(kick.uses_pkce());
        let url = kick.authorize_url("https://api.cyex.tv/cb", "st", Some("chal"), false);
        assert_eq!(url.host_str(), Some("id.kick.com"));
        let q = query(&url);
        assert!(q.contains(&("scope".into(), "user:read".into())));
        assert!(q.contains(&("code_challenge".into(), "chal".into())));
        assert!(q.contains(&("code_challenge_method".into(), "S256".into())));
        assert!(q.contains(&("response_type".into(), "code".into())));
    }

    #[test]
    fn discord_authorize_url_asks_for_identify_only_with_pkce() {
        let discord = provider(Platform::Discord);
        assert!(discord.uses_pkce());
        let url = discord.authorize_url("https://api.cyex.tv/cb", "st", Some("chal"), false);
        assert_eq!(url.host_str(), Some("discord.com"));
        assert_eq!(url.path(), "/oauth2/authorize");
        let q = query(&url);
        assert!(q.contains(&("scope".into(), "identify".into())));
        assert!(q.contains(&("code_challenge_method".into(), "S256".into())));
    }

    #[test]
    fn a_token_lives_as_long_as_its_answer_says() {
        for (body, seconds) in [
            (r#"{ "expires_in": 5011271 }"#, 5_011_271),
            (r#"{ "expires_in": "7200" }"#, 7200),
            (r#"{ "data": { "expires_in": 60 } }"#, 60),
            (r#"{ "access_token": "x" }"#, 3600),
            ("not JSON", 3600),
        ] {
            assert_eq!(lives_for(body.as_bytes()), Duration::from_secs(seconds));
        }
    }

    #[test]
    fn endpoints_can_move_for_tests() {
        let base = Url::parse("http://127.0.0.1:9999").unwrap();
        let e = Endpoints::at(&base, Platform::Kick);
        assert_eq!(e.token.as_str(), "http://127.0.0.1:9999/kick/oauth/token");
        assert_eq!(
            e.user.as_str(),
            "http://127.0.0.1:9999/kick/public/v1/users"
        );
    }

    #[test]
    fn users_are_checked() {
        let ok = check_user(
            Platform::Twitch,
            "123".into(),
            "name".into(),
            "  ".into(),
            Some("http://insecure.example/a.png".into()),
        )
        .unwrap();
        assert_eq!(ok.display_name, "name");
        assert_eq!(ok.avatar, None);

        for (id, login) in [("", "a"), ("12a", "a"), ("1", ""), ("1", "has space")] {
            assert!(
                check_user(Platform::Kick, id.into(), login.into(), "x".into(), None).is_err(),
                "{id:?} {login:?}"
            );
        }
    }

    #[test]
    fn hidden_characters_are_stripped_from_display_names() {
        let user = |login: &str, display: &str| {
            check_user(
                Platform::Twitch,
                "1".into(),
                login.into(),
                display.into(),
                None,
            )
        };
        assert_eq!(
            user("bob", "Bo\u{202E}b\u{200B}").unwrap().display_name,
            "Bob"
        );
        assert_eq!(user("bob", "\u{3164}").unwrap().display_name, "bob");
        assert!(user("b\u{200B}ob", "Bob").is_err());
    }

    fn kick(json: &str) -> Result<Option<RawUser>, String> {
        kick_user(json.as_bytes())
    }

    #[test]
    fn kick_users_are_read_as_documented() {
        // The shape of docs.kick.com/apis/users (and the auth_flow fixture).
        let user = kick(
            r#"{"data":[{"email":"a@example.com","name":"Seryxx","profile_picture":"https://files.kick.com/images/user/1/profile_image/conversion/x-fullsize.webp","user_id":4377088}],"message":"OK"}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(user.0, "4377088");
        assert_eq!(user.1, "Seryxx");
        assert_eq!(user.2, "Seryxx");
        assert!(user.3.unwrap().starts_with("https://files.kick.com/"));
        let checked = check_user(Platform::Kick, user.0, user.1, user.2, None).unwrap();
        assert_eq!(checked.login, "Seryxx");
    }

    #[test]
    fn kick_users_are_read_loosely() {
        // `user_id` as a string, no picture.
        let user = kick(
            r#"{"data":[{"user_id":"123","name":"a_b","profile_picture":null}],"message":""}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!((user.0.as_str(), user.3), ("123", None));
        // An empty picture, no `message`, `data` as one object.
        let user = kick(r#"{"data":{"user_id":7,"name":"x","profile_picture":""}}"#)
            .unwrap()
            .unwrap();
        assert_eq!((user.0.as_str(), user.3), ("7", None));
        // The picture missing altogether, a padded name.
        let user = kick(r#"{"data":[{"user_id":9,"name":" Pad "}]}"#)
            .unwrap()
            .unwrap();
        assert_eq!(user.1, "Pad");
        // An empty list is no user, which `user` reports as such.
        assert_eq!(kick(r#"{"data":[],"message":"OK"}"#).unwrap(), None);
    }

    #[test]
    fn kick_user_errors_name_the_shape_never_the_values() {
        let err = kick(r#"{"data":[{"email":"secret@example.com","name":"x"}]}"#).unwrap_err();
        assert!(err.contains("no user_id"), "{err}");
        assert!(err.contains("email: string"), "{err}");
        assert!(!err.contains("secret@example.com"), "{err}");
        let err = kick(r#"{"data":[{"user_id":1,"name":null}]}"#).unwrap_err();
        assert!(err.contains("no name"), "{err}");
        let err = kick(r#"{"message":"Unauthorized"}"#).unwrap_err();
        assert!(err.contains("no data"), "{err}");
        assert!(kick("<html>").unwrap_err().starts_with("not JSON"));
    }

    #[test]
    fn token_answers_are_read_loosely_and_never_logged() {
        // Kick's documented answer, with `expires_in` as a number or a string.
        for body in [
            r#"{"access_token":"tok","token_type":"Bearer","refresh_token":"r","expires_in":7200,"scope":"user:read"}"#,
            r#"{"access_token":"tok","token_type":"Bearer","refresh_token":"r","expires_in":"7200","scope":"user:read"}"#,
            r#"{"data":{"access_token":"tok"},"message":"OK"}"#,
        ] {
            assert_eq!(access_token(body.as_bytes()).unwrap(), "tok", "{body}");
        }
        let err =
            access_token(br#"{"access_token":"","refresh_token":"keep-me-secret"}"#).unwrap_err();
        assert!(err.contains("refresh_token: string"), "{err}");
        assert!(!err.contains("keep-me-secret"), "{err}");
        let err = access_token(b"access_token=tok&scope=x").unwrap_err();
        assert!(!err.contains("tok&"), "{err}");
    }

    #[test]
    fn refusals_carry_status_type_ray_and_a_short_body() {
        let answer = |status: u16, ray: Option<&str>, body: &str| Answer {
            status: reqwest::StatusCode::from_u16(status).unwrap(),
            content_type: Some("text/plain".to_owned()),
            cf_ray: ray.map(str::to_owned),
            body: body.as_bytes().to_vec(),
        };
        let edge =
            answer(403, Some("abc-FRA"), "error code: 1010").refusal(Platform::Kick, "token");
        assert!(edge.contains("403 Forbidden"), "{edge}");
        assert!(edge.contains("cf-ray abc-FRA"), "{edge}");
        assert!(edge.contains("Cloudflare edge"), "{edge}");
        let empty = answer(401, None, "").refusal(Platform::Kick, "token");
        assert!(empty.ends_with("(empty body)"), "{empty}");
        let long = answer(400, None, &"x".repeat(1000)).refusal(Platform::Kick, "user");
        assert!(long.len() < 400, "{long}");
    }

    /// A local Kick: the token endpoint refuses form client credentials with a bare 401 and takes
    /// HTTP Basic, as reported in KickEngineering/KickDevDocs#428.
    async fn mock_kick(basic_only: bool) -> (Url, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use axum::Router;
        use axum::http::{HeaderMap, StatusCode};
        use axum::response::IntoResponse;
        use axum::routing::{get, post};
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};

        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = Arc::clone(&seen);
        let app = Router::new()
            .route(
                "/kick/oauth/token",
                post(
                    move |headers: HeaderMap,
                          axum::Form(f): axum::Form<HashMap<String, String>>| {
                        let log = Arc::clone(&log);
                        async move {
                            let basic = headers.get("authorization").is_some();
                            log.lock().unwrap().push(if basic { "basic" } else { "form" }.into());
                            assert_eq!(f["code_verifier"], "verifier");
                            assert_eq!(f["grant_type"], "authorization_code");
                            if basic_only && !basic {
                                return StatusCode::UNAUTHORIZED.into_response();
                            }
                            if basic {
                                assert!(!f.contains_key("client_secret"));
                            } else {
                                assert_eq!(f["client_secret"], "secret");
                            }
                            (
                                [("content-type", "application/json")],
                                r#"{"access_token":"kick-token","token_type":"Bearer","refresh_token":"r","expires_in":7200,"scope":"user:read"}"#,
                            )
                                .into_response()
                        }
                    },
                ),
            )
            .route(
                "/kick/public/v1/users",
                get(|headers: HeaderMap| async move {
                    if headers.get("authorization").and_then(|v| v.to_str().ok())
                        != Some("Bearer kick-token")
                    {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    assert_eq!(headers["accept"], "application/json");
                    (
                        [("content-type", "application/json")],
                        r#"{"data":[{"email":"a@example.com","name":"KickUser","profile_picture":"","user_id":"4377088"}],"message":"OK"}"#,
                    )
                        .into_response()
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, seen)
    }

    async fn kick_sign_in(basic_only: bool) -> (PlatformUser, Vec<String>) {
        let (base, seen) = mock_kick(basic_only).await;
        let kick = Provider::new(
            Platform::Kick,
            ClientCreds {
                client_id: "cid".to_owned(),
                client_secret: "secret".to_owned(),
            },
            Endpoints::at(&base, Platform::Kick),
        );
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::new();
        let token = kick
            .exchange(&http, "code", Some("verifier"), "https://api.cyex.tv/cb")
            .await
            .unwrap();
        assert_eq!(token, "kick-token");
        let user = kick.user(&http, &token).await.unwrap();
        let seen = seen.lock().unwrap().clone();
        (user, seen)
    }

    #[tokio::test]
    async fn kick_exchange_sends_documented_form_credentials_first() {
        let (user, seen) = kick_sign_in(false).await;
        assert_eq!(seen, ["form"]);
        assert_eq!(user.id, "4377088");
        assert_eq!(user.login, "KickUser");
        assert_eq!(user.avatar, None);
    }

    #[tokio::test]
    async fn kick_exchange_retries_a_bare_401_with_http_basic() {
        let (user, seen) = kick_sign_in(true).await;
        assert_eq!(seen, ["form", "basic"]);
        assert_eq!(user.id, "4377088");
    }
}
