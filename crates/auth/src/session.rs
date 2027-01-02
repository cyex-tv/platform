//! Who is calling: a site session from the cookie, or an app session or console token
//! (ADR 0028) from a Bearer token.

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, Method};
use chrono::{Duration, Utc};
use cyex_tv_db::issued_tokens;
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
    /// What that app session may do (ADR 0083): the scopes the person allowed, cut down to the
    /// app's scopes of now. Empty for every other session.
    pub app_scopes: Vec<String>,
    /// The app is held to its scopes (`app::AppClient::only_scopes`, ADR 0122): what they don't
    /// name is refused, everywhere.
    pub only_scopes: bool,
    /// The staff-made API token (ADR 0091) the request came with. It acts as the account without
    /// staff permissions; `kind` is `Console` and `token_hash` is its own.
    pub issued_token: Option<Uuid>,
    /// The request came from an address staff stopped uploads from (ADR 0097).
    pub uploads_stopped: bool,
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

/// The token from `Authorization: Bearer <token>`, if the header has that form.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// The caller behind a staff-made API token (ADR 0091). Never the owner's powers.
async fn issued_token_caller(
    conn: &mut sqlx::PgConnection,
    hash: TokenHash,
) -> Result<Option<Caller>, AuthError> {
    let Some(token) = issued_tokens::find_active(conn, &hash).await? else {
        return Ok(None);
    };
    if token
        .last_used_at
        .is_none_or(|at| Utc::now() - at > touch_after())
        && let Err(err) = issued_tokens::touch(conn, token.id).await
    {
        tracing::warn!(error = %err, "issued token touch failed");
    }
    Ok(Some(Caller {
        account_id: token.account_id,
        owner: false,
        token_hash: hash,
        kind: SessionKind::Console,
        via: Via::Bearer,
        app_client: None,
        app_scopes: Vec::new(),
        only_scopes: false,
        issued_token: Some(token.id),
        uploads_stopped: false,
    }))
}

impl Caller {
    /// Whether this is the person on the website: the cookie session, not a token someone holds
    /// for them (an app's, a console token or one staff made).
    pub fn is_site(&self) -> bool {
        self.via == Via::Cookie && self.kind == SessionKind::Site
    }

    /// What the caller's requests count under where a limit is per account. The website's own
    /// session has a count of its own, so nothing the person allowed can use up the requests they
    /// need to sign it out; apps and API tokens share the other, but for an app held to its scopes,
    /// which has its own.
    pub fn quota_key(&self) -> String {
        let account = cyex_tv_db::ids::to_text(self.account_id);
        match &self.app_client {
            _ if self.is_site() => account,
            Some(client) if self.only_scopes => format!("{account} {client}"),
            _ => format!("{account} tokens"),
        }
    }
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
            return match via {
                Via::Bearer => issued_token_caller(&mut conn, hash).await,
                Via::Cookie => Ok(None),
            };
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
        let owner =
            kind == SessionKind::Site && self.is_owner(&mut conn, session.account_id).await?;
        // An app session counts only while its app does: a registered app that was deleted, or
        // whose owner is deleted or blocked, signs its sessions out here too (ADR 0083), behind
        // the deletes that end them.
        let mut app_scopes = Vec::new();
        let mut only_scopes = false;
        if let Some(client_id) = session.app_client_id.as_deref() {
            let Some(client) = crate::app::find_client(&mut conn, client_id).await? else {
                return Ok(None);
            };
            let stored = cyex_tv_db::developer_apps::session_scopes(&mut conn, session.id)
                .await?
                .flatten();
            app_scopes = crate::app::granted(&client, stored.as_deref());
            only_scopes = client.only_scopes;
        }
        Ok(Some(Caller {
            account_id: session.account_id,
            owner,
            token_hash: hash,
            kind,
            via,
            app_client: session.app_client_id,
            app_scopes,
            only_scopes,
            issued_token: None,
            uploads_stopped: false,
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
            app_scopes: Vec::new(),
            only_scopes: false,
            issued_token: None,
            uploads_stopped: false,
        }))
    }

    /// Whether any of these accounts is one of the owners in `CYEX_TV_OWNER_IDS`.
    pub async fn any_owner(
        &self,
        conn: &mut sqlx::PgConnection,
        accounts: &[Uuid],
    ) -> Result<bool, AuthError> {
        let owners = &self.config().owners;
        if owners.is_empty() {
            return Ok(false);
        }
        Ok(cyex_tv_db::accounts::any_is_any_of(
            conn,
            accounts,
            &owners.identities,
            &owners.accounts,
        )
        .await?)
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

    /// Ends the caller's session, and with it the account's console token (ADR 0029: it rotates
    /// whenever a session signs out) and the app sign-ins the session allowed that weren't picked
    /// up yet (ADR 0021). An app held to its scopes ends its own session only. Returns the `Set-Cookie` that clears the cookie, which is sent even when
    /// there was no session, so a stale cookie goes away too.
    pub async fn sign_out(
        &self,
        db: &PgPool,
        caller: Option<&Caller>,
    ) -> Result<String, AuthError> {
        if let Some(caller) = caller {
            let mut conn = db.acquire().await?;
            // A staff-made token ends alone: it is no session of the person's.
            if let Some(id) = caller.issued_token {
                issued_tokens::delete(&mut conn, id, Some(caller.account_id)).await?;
                return Ok(cookies::clear_session(self.config()));
            }
            let mut tx = sqlx::Connection::begin(&mut *conn).await?;
            sessions::delete(&mut tx, &caller.token_hash).await?;
            if !caller.only_scopes {
                sessions::end_console(&mut tx, caller.account_id).await?;
            }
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
    fn the_website_counts_apart_from_tokens() {
        let site = Caller {
            account_id: Uuid::nil(),
            owner: false,
            token_hash: [0; 32],
            kind: SessionKind::Site,
            via: Via::Cookie,
            app_client: None,
            app_scopes: Vec::new(),
            only_scopes: false,
            issued_token: None,
            uploads_stopped: false,
        };
        let app = Caller {
            kind: SessionKind::App,
            via: Via::Bearer,
            app_client: Some("cyex-deck".to_owned()),
            ..site.clone()
        };
        let console = Caller {
            kind: SessionKind::Console,
            via: Via::Bearer,
            ..site.clone()
        };
        assert!(site.is_site() && !app.is_site() && !console.is_site());
        assert_ne!(site.quota_key(), app.quota_key());
        assert_eq!(app.quota_key(), console.quota_key());
        let held = Caller {
            only_scopes: true,
            ..app.clone()
        };
        assert_ne!(held.quota_key(), app.quota_key());
        assert_ne!(held.quota_key(), site.quota_key());
        let other = Caller {
            account_id: Uuid::max(),
            ..site.clone()
        };
        assert_ne!(site.quota_key(), other.quota_key());
    }

    #[test]
    fn lifetimes_match_adr_0009() {
        assert_eq!(ttl(SessionKind::Site), Duration::days(30));
        assert_eq!(ttl(SessionKind::App), Duration::days(90));
        assert_eq!(ttl(SessionKind::Console), Duration::days(3));
    }
}
