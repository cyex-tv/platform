//! Who is calling: a site session from the cookie, or an app session or console token
//! (ADR 0028) from a Bearer token.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, Method};
use chrono::{Duration, Utc};
use cyex_tv_db::sessions::{self, SessionKind, TokenHash};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AuthError;
use crate::flow::Auth;
use crate::{cookies, origin, tokens};

/// How the caller proved who they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Cookie,
    Bearer,
}

/// A signed-in caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub account_id: Uuid,
    /// Named by `CYEX_TV_OWNER_IDS`: holds every permission (ADR 0010).
    pub owner: bool,
    pub token_hash: TokenHash,
    pub kind: SessionKind,
    pub via: Via,
    /// The app that signed in through `/v1/auth/app` (ADR 0021). Such a session may run only the
    /// mutations its scopes name (`app::allows_mutation`).
    pub app_client: Option<String>,
}

/// How long a session lasts (ADR 0009): site 30 days after its last use, app 90 days. A console
/// token (ADR 0028) lasts 3 days from when it was made and is never slid (ADR 0029).
pub fn ttl(kind: SessionKind) -> Duration {
    match kind {
        SessionKind::Site => Duration::days(30),
        SessionKind::App => Duration::days(90),
        SessionKind::Console => Duration::days(3),
    }
}

/// A session is written back (`last_seen_at`, sliding expiry) at most this often.
pub fn touch_after() -> Duration {
    Duration::hours(1)
}

/// How long an account's owner check is kept (`OwnerCache`).
pub const OWNER_TTL: std::time::Duration = std::time::Duration::from_secs(60);
/// Accounts kept at most; past this, expired ones go, then all of them.
const OWNER_ENTRIES: usize = 10_000;

/// Whether an account is an owner, as last looked up, per instance. Every request of a site
/// session asks, and the answer only changes when an identity is linked or unlinked (which
/// drops the entry here, `Auth::forget_owner`) or the owner list is edited (a restart). Another
/// instance learns of a link or unlink when its entry runs out, [`OWNER_TTL`] at most.
pub(crate) struct OwnerCache {
    ttl: std::time::Duration,
    seen: Mutex<HashMap<Uuid, (Instant, bool)>>,
}

impl OwnerCache {
    pub(crate) fn new(ttl: std::time::Duration) -> Self {
        Self {
            ttl,
            seen: Mutex::new(HashMap::new()),
        }
    }

    fn seen(&self) -> MutexGuard<'_, HashMap<Uuid, (Instant, bool)>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The answer looked up less than `ttl` ago, if there is one.
    pub(crate) fn get(&self, account_id: Uuid) -> Option<bool> {
        self.seen()
            .get(&account_id)
            .filter(|(at, _)| at.elapsed() < self.ttl)
            .map(|(_, owner)| *owner)
    }

    pub(crate) fn put(&self, account_id: Uuid, owner: bool) {
        let mut seen = self.seen();
        if seen.len() >= OWNER_ENTRIES && !seen.contains_key(&account_id) {
            let ttl = self.ttl;
            seen.retain(|_, (at, _)| at.elapsed() < ttl);
            if seen.len() >= OWNER_ENTRIES {
                seen.clear();
            }
        }
        seen.insert(account_id, (Instant::now(), owner));
    }

    pub(crate) fn forget(&self, account_id: Uuid) {
        self.seen().remove(&account_id);
    }
}

impl Default for OwnerCache {
    fn default() -> Self {
        Self::new(OWNER_TTL)
    }
}

/// The token from `Authorization: Bearer <token>`, if the header has that form.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

impl Auth {
    /// The caller, if the request carries a live session.
    ///
    /// - A Bearer token must be an app sign-in's session (one that names its client, ADR 0021)
    ///   or a console token (ADR 0028); when one is sent the cookie is ignored.
    /// - The cookie must be a site session. On a write (anything but GET, HEAD and OPTIONS) it
    ///   counts only with `Origin` set to the site; otherwise the request fails with `bad_origin`
    ///   rather than quietly running signed out.
    pub async fn caller(
        &self,
        db: &PgPool,
        method: &Method,
        headers: &HeaderMap,
    ) -> Result<Option<Caller>, AuthError> {
        let (token, via) = if let Some(token) = bearer(headers) {
            (token.to_owned(), Via::Bearer)
        } else if let Some(token) = cookies::read(headers, cookies::SESSION) {
            if !origin::is_safe(method) && !origin::is_allowed(self.config(), headers) {
                return Err(AuthError::BadOrigin);
            }
            (token, Via::Cookie)
        } else {
            return Ok(None);
        };
        if !tokens::is_well_formed(&token) {
            return Ok(None);
        }

        let hash = tokens::hash(&token);
        let mut conn = db.acquire().await?;
        let Some(session) = sessions::find_active(&mut conn, &hash).await? else {
            return Ok(None);
        };
        let kind = session.kind;
        let fits = match (via, kind) {
            (Via::Cookie, SessionKind::Site) | (Via::Bearer, SessionKind::Console) => true,
            // Unscoped app sessions are retired (ADR 0021, amendment of 2026/11/20): an app's
            // Bearer token counts only for an app that signed in through `/v1/auth/app`. The
            // database refuses new ones too; this is the second line.
            (Via::Bearer, SessionKind::App) => session.app_client_id.is_some(),
            _ => false,
        };
        if !fits {
            return Ok(None);
        }
        if Utc::now() - session.last_seen_at > touch_after()
            && let Err(err) = sessions::touch(&mut conn, &hash, ttl(kind)).await
        {
            tracing::warn!(error = %err, "session touch failed");
        }
        // Only the website's own session is ever the owner. An app sign-in (ADR 0021) holds no
        // staff grants at all; a console token (ADR 0028) holds the account's roles, but not the
        // owner's all-permissions (owner-only work stays on the website).
        let owner = kind == SessionKind::Site
            && self
                .is_owner_recently(&mut conn, session.account_id)
                .await?;
        Ok(Some(Caller {
            account_id: session.account_id,
            owner,
            token_hash: hash,
            kind,
            via,
            app_client: session.app_client_id,
        }))
    }

    /// The cookie's session when its account's deletion is pending and can still be restored
    /// (ADR 0019). `caller` never answers with these; this one may only see and undo the
    /// deletion, or sign out. Cookie only, with the same `Origin` rule.
    pub async fn restorable_caller(
        &self,
        db: &PgPool,
        method: &Method,
        headers: &HeaderMap,
    ) -> Result<Option<Caller>, AuthError> {
        if bearer(headers).is_some() {
            return Ok(None);
        }
        let Some(token) = cookies::read(headers, cookies::SESSION) else {
            return Ok(None);
        };
        if !origin::is_safe(method) && !origin::is_allowed(self.config(), headers) {
            return Err(AuthError::BadOrigin);
        }
        if !tokens::is_well_formed(&token) {
            return Ok(None);
        }
        let hash = tokens::hash(&token);
        let mut conn = db.acquire().await?;
        let Some(session) = sessions::find_restorable(&mut conn, &hash).await? else {
            return Ok(None);
        };
        Ok(Some(Caller {
            account_id: session.account_id,
            owner: false,
            token_hash: hash,
            kind: SessionKind::Site,
            via: Via::Cookie,
            app_client: None,
        }))
    }

    /// Whether the account is one of the owners in `CYEX_TV_OWNER_IDS`.
    pub async fn is_owner(
        &self,
        conn: &mut sqlx::PgConnection,
        account_id: Uuid,
    ) -> Result<bool, AuthError> {
        let owners = &self.config().owners;
        if owners.is_empty() {
            return Ok(false);
        }
        Ok(
            cyex_tv_db::accounts::is_any_of(conn, account_id, &owners.identities, &owners.accounts)
                .await?,
        )
    }

    /// [`Self::is_owner`] for the caller of a request: the answer of the last [`OWNER_TTL`] when
    /// there is one, so a signed-in request doesn't ask the database each time. Checks that
    /// decide something about an owner (demoting, restricting) use `is_owner` itself.
    async fn is_owner_recently(
        &self,
        conn: &mut sqlx::PgConnection,
        account_id: Uuid,
    ) -> Result<bool, AuthError> {
        if self.config().owners.is_empty() {
            return Ok(false);
        }
        if let Some(owner) = self.owners.get(account_id) {
            return Ok(owner);
        }
        let owner = self.is_owner(conn, account_id).await?;
        self.owners.put(account_id, owner);
        Ok(owner)
    }

    /// Drops what this instance remembers about whether the account is an owner. Call it when
    /// one of the account's identities is linked or unlinked.
    pub fn forget_owner(&self, account_id: Uuid) {
        self.owners.forget(account_id);
    }

    /// Ends the caller's session, and the account's console token with it (ADR 0029: it rotates
    /// whenever a session signs out). Returns the `Set-Cookie` that clears the cookie, which is
    /// sent even when there was no session, so a stale cookie goes away too.
    pub async fn sign_out(
        &self,
        db: &PgPool,
        caller: Option<&Caller>,
    ) -> Result<String, AuthError> {
        if let Some(caller) = caller {
            let mut conn = db.acquire().await?;
            let mut tx = sqlx::Connection::begin(&mut *conn).await?;
            sessions::delete(&mut tx, &caller.token_hash).await?;
            sessions::end_console(&mut tx, caller.account_id).await?;
            tx.commit().await?;
        }
        Ok(cookies::clear_session(self.config()))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn bearer_is_parsed() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer(&headers), None);
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer abc"));
        assert_eq!(bearer(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, HeaderValue::from_static("bearer  abc "));
        assert_eq!(bearer(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert_eq!(bearer(&headers), None);
    }

    #[test]
    fn owner_checks_are_kept_until_forgotten_or_old() {
        let cache = OwnerCache::default();
        let (owner, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(cache.get(owner), None);
        cache.put(owner, true);
        cache.put(other, false);
        assert_eq!(cache.get(owner), Some(true));
        assert_eq!(cache.get(other), Some(false));
        // A link or unlink drops the account's answer, and only that one.
        cache.forget(owner);
        assert_eq!(cache.get(owner), None);
        assert_eq!(cache.get(other), Some(false));
        // A newer answer replaces the old one.
        cache.put(other, true);
        assert_eq!(cache.get(other), Some(true));

        // An old answer is not used.
        let short = OwnerCache::new(std::time::Duration::from_millis(30));
        short.put(owner, true);
        assert_eq!(short.get(owner), Some(true));
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(short.get(owner), None);
        assert_eq!(OWNER_TTL, std::time::Duration::from_secs(60));
    }

    #[test]
    fn the_owner_cache_stays_bounded() {
        let cache = OwnerCache::default();
        for n in 0..(OWNER_ENTRIES as u128 + 10) {
            cache.put(Uuid::from_u128(n), false);
        }
        assert!(cache.seen().len() <= OWNER_ENTRIES);
        // The newest answer is there.
        assert_eq!(
            cache.get(Uuid::from_u128(OWNER_ENTRIES as u128 + 9)),
            Some(false)
        );
    }

    #[test]
    fn forgetting_an_owner_reaches_the_cache_of_auth() {
        let auth = Auth::new(crate::AuthConfig::from_source(|_| None).unwrap()).unwrap();
        let account = Uuid::from_u128(7);
        auth.owners.put(account, true);
        auth.forget_owner(account);
        assert_eq!(auth.owners.get(account), None);
    }

    #[test]
    fn lifetimes_match_adr_0009() {
        assert_eq!(ttl(SessionKind::Site), Duration::days(30));
        assert_eq!(ttl(SessionKind::App), Duration::days(90));
        assert_eq!(ttl(SessionKind::Console), Duration::days(3));
    }
}
