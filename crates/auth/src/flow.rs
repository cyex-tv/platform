//! The sign-in flow (ADR 0009):
//!
//! 1. `start`: store a fresh `state` (its hash) with the PKCE verifier and `return_to`, set the
//!    pre-login cookie to `state`, and send the browser to the platform.
//! 2. `finish`: the platform sends the browser back with `code` and `state`. The `state` must match
//!    the cookie and a stored row, which is taken so it can't be replayed. The code is traded for
//!    an access token, the user is read, the token is revoked, and the account is signed in to (or
//!    the identity linked). A new site session replaces the old one.

use std::sync::Arc;

use chrono::Duration;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::oauth_states::{self, NewOAuthState};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{app_auth, audit, channels, ids, ip_restrictions, notifications, seen, sets};
use cyex_tv_shared::model::Platform;
use serde_json::json;
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

use crate::config::{AuthConfig, ProviderConfig};
use crate::error::AuthError;
use crate::providers::{self, Provider};
use crate::session::{Caller, Via, ttl};
use crate::{cookies, return_to, tokens};

/// Where signing in to an account whose deletion can still be undone lands (ADR 0019).
pub const RESTORE_PATH: &str = "/restore";

/// The session a link was started from, looked up again in the transaction that acts for it: the
/// platform took its time, and the person may have signed out or deleted the account meanwhile.
async fn lock_linker(tx: &mut PgConnection, by: &Caller) -> Result<(), AuthError> {
    if sessions::lock_live(&mut *tx, by.account_id, &by.token_hash)
        .await?
        .is_some()
    {
        return Ok(());
    }
    Err(match accounts::get(tx, by.account_id).await? {
        Some(account) if account.deleted_at.is_none() => AuthError::SignedOut,
        _ => AuthError::AccountDeleted,
    })
}

/// How long a sign-in may take between leaving for the platform and coming back.
pub fn state_ttl() -> Duration {
    Duration::minutes(10)
}

pub struct Auth {
    cfg: AuthConfig,
    http: reqwest::Client,
    twitch: Option<Arc<Provider>>,
    kick: Option<Arc<Provider>>,
    discord: Option<Arc<Provider>>,
}

/// Where to send the browser to sign in, and the pre-login cookie to set on the way.
#[derive(Debug)]
pub struct Started {
    pub location: String,
    pub set_cookie: String,
}

/// A finished sign-in: where to send the browser and the cookies to set.
#[derive(Debug)]
pub struct Finished {
    pub location: String,
    pub set_cookies: Vec<String>,
    pub account_id: Uuid,
    /// The sign-in made a new account.
    pub created: bool,
    /// An identity the caller's account didn't have was linked to it. False for a sign-in, and
    /// for linking one again that is there already.
    pub linked: bool,
}

/// The callback's query string.
#[derive(Clone, Debug, Default)]
pub struct Callback<'a> {
    pub code: Option<&'a str>,
    pub state: Option<&'a str>,
    pub error: Option<&'a str>,
    /// The browser's `User-Agent`, kept with the session to name the device (`mySessions`).
    pub user_agent: Option<&'a str>,
    /// The client's public address (`ratelimit::public_network`), when known.
    pub address: Option<&'a str>,
    /// The browser's `cyex_tv_browser` cookie, if it has one (ADR 0097).
    pub browser: Option<&'a str>,
}

impl Auth {
    pub fn new(cfg: AuthConfig) -> Result<Self, reqwest::Error> {
        // reqwest is built without a crypto provider (see the workspace Cargo.toml); use ring.
        // Installing twice fails harmlessly, so a second `Auth` (tests) is fine.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(providers::TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("cyex.tv (+https://cyex.tv)")
            .build()?;
        let provider = |platform, pc: &Option<ProviderConfig>| {
            pc.as_ref().map(|pc| {
                Arc::new(Provider::new(
                    platform,
                    pc.creds.clone(),
                    pc.endpoints.clone(),
                ))
            })
        };
        Ok(Self {
            twitch: provider(Platform::Twitch, &cfg.twitch),
            kick: provider(Platform::Kick, &cfg.kick),
            discord: provider(Platform::Discord, &cfg.discord),
            http,
            cfg,
        })
    }

    pub fn config(&self) -> &AuthConfig {
        &self.cfg
    }

    fn provider(&self, platform: Platform) -> Result<&Arc<Provider>, AuthError> {
        match platform {
            Platform::Twitch => self.twitch.as_ref(),
            Platform::Kick => self.kick.as_ref(),
            Platform::Discord => self.discord.as_ref(),
        }
        .ok_or(AuthError::NotConfigured)
    }

    /// The Twitch or Kick account with this ID as the platform has it now (`Provider::user_by_id`).
    pub async fn user_by_id(
        &self,
        platform: Platform,
        id: &str,
    ) -> Result<Option<providers::PlatformUser>, AuthError> {
        self.provider(platform)?.user_by_id(&self.http, id).await
    }

    /// The callback URL registered with the platform: `{public_url}/v1/auth/{platform}/callback`.
    pub fn redirect_uri(&self, platform: Platform) -> String {
        let base = self.cfg.public_url.as_str().trim_end_matches('/');
        format!("{base}/v1/auth/{platform}/callback")
    }

    /// Step 1. With `link`, the caller must be signed in with the site cookie, and the platform
    /// is linked to their account at the end instead of signed in with.
    pub async fn start(
        &self,
        db: &PgPool,
        platform: Platform,
        return_to: Option<&str>,
        link: bool,
        caller: Option<&Caller>,
    ) -> Result<Started, AuthError> {
        let provider = self.provider(platform)?;
        let return_to = return_to::resolve(&self.cfg, return_to)?;
        let link_account_id = match (link, caller) {
            (false, _) => None,
            (true, Some(caller)) if caller.via == Via::Cookie => Some(caller.account_id),
            (true, _) => return Err(AuthError::SignedOut),
        };

        let state = tokens::random_token();
        let verifier = tokens::random_token();
        let mut conn = db.acquire().await?;
        oauth_states::create(
            &mut conn,
            &tokens::hash(&state),
            &NewOAuthState {
                platform,
                code_verifier: &verifier,
                return_to: &return_to,
                link_account_id,
                ttl: state_ttl(),
            },
        )
        .await?;

        let challenge = provider
            .uses_pkce()
            .then(|| tokens::pkce_challenge(&verifier));
        let location = provider
            .authorize_url(
                &self.redirect_uri(platform),
                &state,
                challenge.as_deref(),
                link,
            )
            .into();
        Ok(Started {
            location,
            set_cookie: cookies::state(&self.cfg, &state, state_ttl()),
        })
    }

    /// Whether staff restrictions on the address (ADR 0097) let this login sign in: `sign_in`
    /// stops everyone but the owners, `new_accounts` only logins without an account.
    async fn address_allows(
        &self,
        conn: &mut sqlx::PgConnection,
        address: &str,
        platform: Platform,
        platform_user_id: &str,
    ) -> Result<(), AuthError> {
        let holds = ip_restrictions::holds(conn, address).await?;
        if !holds.sign_in && !holds.new_accounts {
            return Ok(());
        }
        let known = accounts::find_identity(conn, platform, platform_user_id).await?;
        let allowed = match known {
            Some(identity) => !holds.sign_in || self.is_owner(conn, identity.account_id).await?,
            None => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(AuthError::IpRestricted)
        }
    }

    /// Step 2. `cookie_state` is the pre-login cookie; `caller` is whoever the request's session
    /// cookie belongs to, if anyone (their session is replaced).
    pub async fn finish(
        &self,
        db: &PgPool,
        platform: Platform,
        query: &Callback<'_>,
        cookie_state: Option<&str>,
        caller: Option<&Caller>,
    ) -> Result<Finished, AuthError> {
        let provider = self.provider(platform)?;
        let state = query.state.filter(|s| tokens::is_well_formed(s));
        let stored = match state {
            Some(state) => {
                let mut conn = db.acquire().await?;
                oauth_states::take(&mut conn, &tokens::hash(state), platform).await?
            }
            None => None,
        };
        if query.error.is_some() {
            return Err(AuthError::Declined);
        }
        let (Some(state), Some(code), Some(stored)) = (state, query.code, stored) else {
            return Err(AuthError::BadState);
        };
        // The state must come back in the cookie of the browser that started the sign-in, so a
        // callback link sent to someone else signs nobody in.
        if cookie_state != Some(state) {
            return Err(AuthError::BadState);
        }
        let linking = match stored.link_account_id {
            Some(link_to) => Some(
                caller
                    .filter(|c| c.via == Via::Cookie && c.account_id == link_to)
                    .ok_or(AuthError::BadState)?,
            ),
            None => None,
        };

        let redirect_uri = self.redirect_uri(platform);
        let verifier = provider
            .uses_pkce()
            .then_some(stored.code_verifier.as_str());
        let access_token = provider
            .exchange(&self.http, code, verifier, &redirect_uri)
            .await?;
        let user = provider.user(&self.http, &access_token).await;
        {
            let provider = Arc::clone(provider);
            let http = self.http.clone();
            tokio::spawn(async move { provider.revoke(&http, &access_token).await });
        }
        let user = user?;
        let profile = Profile {
            platform,
            platform_user_id: &user.id,
            login: &user.login,
            display_name: &user.display_name,
            avatar: user.avatar.as_deref(),
        };

        let mut conn = db.acquire().await?;
        if linking.is_none()
            && let Some(address) = query.address
        {
            self.address_allows(&mut conn, address, platform, &user.id)
                .await?;
        }
        let mut restoring = false;
        let (account_id, created, linked) = match linking {
            Some(by) => {
                let mut tx = conn.begin().await?;
                lock_linker(&mut tx, by).await?;
                let linked = accounts::link(&mut tx, by.account_id, profile).await?.added;
                // Another way into the account: its owner is told, whoever added it.
                if linked {
                    audit::write(
                        &mut tx,
                        &audit::NewEntry {
                            actor: Some(by.account_id),
                            action: "account.identity_linked",
                            target_kind: "account",
                            target_id: &ids::to_text(by.account_id),
                            before: None,
                            after: Some(json!({ "platform": platform })),
                        },
                    )
                    .await?;
                    notifications::create(
                        &mut tx,
                        by.account_id,
                        "account.identity_linked",
                        &json!({ "platform": platform, "login": user.login }),
                    )
                    .await?;
                }
                // A hold the identity carried may have blocked the account.
                let blocked = accounts::get(&mut tx, by.account_id)
                    .await?
                    .filter(|a| a.blocked_at.is_some());
                tx.commit().await?;
                if let Some(account) = blocked {
                    return Err(AuthError::AccountBlocked(account.blocked_until));
                }
                (by.account_id, false, linked)
            }
            None => {
                let signed_in = accounts::sign_in(&mut conn, profile).await?;
                if signed_in.account.blocked_at.is_some() {
                    return Err(AuthError::AccountBlocked(signed_in.account.blocked_until));
                }
                // A deletion still within its undo window (ADR 0019): sign in to the page that
                // offers to restore it. The session can do nothing else until then.
                if signed_in.account.restorable(chrono::Utc::now()) {
                    restoring = true;
                } else if signed_in.account.deleted_at.is_some() {
                    return Err(AuthError::AccountDeleted);
                }
                // A new account starts with a channel set named after it (ADR 0017).
                if signed_in.created {
                    let name = match user.display_name.trim() {
                        "" => user.login.trim(),
                        name => name,
                    };
                    sets::create_default(&mut conn, signed_in.account.id, name).await?;
                    // And a personal set, with its slots (ADR 0038).
                    sets::ensure_personal(&mut conn, signed_in.account.id).await?;
                }
                (signed_in.account.id, signed_in.created, false)
            }
        };

        // A fresh session on every sign-in and link, so a token planted before sign-in is
        // worth nothing after it.
        let token = tokens::random_token();
        let mut tx = conn.begin().await?;
        // Looked at again with the account locked: since the login was found, it may have been
        // disconnected, or the account blocked. Neither gets a session or a channel.
        let live = match linking {
            Some(by) => lock_linker(&mut tx, by).await.map(|()| true)?,
            None => sessions::lock_account(&mut tx, account_id).await?,
        };
        if !live && !restoring {
            return Err(match accounts::get(&mut tx, account_id).await? {
                Some(account) if account.blocked_at.is_some() => {
                    AuthError::AccountBlocked(account.blocked_until)
                }
                _ => AuthError::AccountDeleted,
            });
        }
        let login = accounts::find_identity(&mut tx, platform, &user.id)
            .await?
            .filter(|i| i.account_id == account_id)
            .ok_or(AuthError::BadState)?;
        // Every streaming identity is a channel on its platform (a Twitch broadcaster's channel
        // ID is their user ID; Kick's `broadcaster_user_id` equals `user_id`). Discord is
        // identity only: no channel.
        if platform.has_channel() {
            channels::signed_in(&mut tx, account_id, platform, &user.id, &user.login).await?;
        }
        let made = sessions::create_with(
            &mut tx,
            &tokens::hash(&token),
            account_id,
            SessionKind::Site,
            ttl(SessionKind::Site),
            query.user_agent,
        )
        .await?;
        // What the session may disconnect (ADR 0009): the login it came in with and later ones. One
        // made by linking goes by the older of the two its owner has shown to be theirs.
        let since = match linking {
            Some(by) => sessions::login_linked_at(&mut tx, &by.token_hash)
                .await?
                .map(|before| before.min(login.linked_at)),
            None => Some(login.linked_at),
        };
        if let Some(since) = since {
            sessions::note_login(&mut tx, made.id, since).await?;
        }
        if let Some(old) = caller.filter(|c| c.via == Via::Cookie) {
            // The same person in the same browser: an app they just allowed isn't turned away.
            if old.account_id == account_id {
                app_auth::pass_on_approvals(&mut tx, &old.token_hash, account_id, made.id).await?;
            }
            sessions::delete(&mut tx, &old.token_hash).await?;
        }
        // Where the account is used from (ADR 0097).
        if let Some(address) = query.address {
            seen::note(
                &mut tx,
                account_id,
                seen::Kind::Ip,
                address,
                query.user_agent,
            )
            .await?;
        }
        let browser = query
            .browser
            .filter(|b| tokens::is_well_formed(b))
            .map_or_else(tokens::random_token, str::to_owned);
        let mark: String = tokens::hash(&browser)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        seen::note(
            &mut tx,
            account_id,
            seen::Kind::Browser,
            &mark,
            query.user_agent,
        )
        .await?;
        tx.commit().await?;

        let location = if restoring {
            self.cfg
                .site_url
                .join(RESTORE_PATH)
                .map_or(stored.return_to, String::from)
        } else {
            stored.return_to
        };
        Ok(Finished {
            location,
            set_cookies: vec![
                cookies::session(&self.cfg, &token, ttl(SessionKind::Site)),
                cookies::clear_state(&self.cfg),
                cookies::browser(&self.cfg, &browser),
            ],
            account_id,
            created,
            linked,
        })
    }
}
