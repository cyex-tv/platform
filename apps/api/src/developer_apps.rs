//! Developer apps (ADR 0083): apps that people outside cyex.tv register so others can sign them
//! in to their cyex.tv account, through the browser (PKCE and a loopback redirect, ADR 0021) or
//! with a device code (RFC 8628).
//!
//! - A signed-in account makes up to `MAX_APPS` on the website (Settings → Account → Developers).
//!   An app is a public client: a `client_id` (`cyex_app_` and 20 base32 characters) and no
//!   secret. The sign-in flows find it through `cyex_tv_auth::app::find_client`.
//! - It asks for some of the scopes third-party apps may have (`app::offered_scopes`). Taking a scope off
//!   takes it off its sessions at once; adding one reaches only sign-ins made after, since the
//!   person never allowed it on the older ones.
//! - Deleting an app signs out everyone it signed in (a database trigger), and so does deleting
//!   the account that owns it; a staff block ends those sign-ins and keeps the app.
//! - Staff can revoke an app or take scopes off it (ADR 0100, `developer_apps_staff`). Its owner
//!   can't undo that: a revoked app can't be changed, neither kind can be deleted, no new app is
//!   registered while one is revoked, and a scope taken from one app isn't given to another.
//! - Website only, like API keys: an app or console token can't register apps.

use axum::http::StatusCode;
use cyex_tv_auth::app::{self as app_auth, CLIENT_ID_PREFIX};
use cyex_tv_auth::{Caller, Via};
use cyex_tv_db::developer_apps::{self, AppFields};
use cyex_tv_db::ids;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{DeveloperApp, DeveloperAppInput};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::Connection;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_script::{Script, UnicodeScript};

use crate::errors::{Audit, bad, db_error, forbidden, limited_as, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::state::AppState;
use crate::views;

/// Apps one account may register.
pub const MAX_APPS: i64 = 5;
pub const NAME_MIN: usize = 2;
pub const NAME_MAX: usize = 40;
pub const DESCRIPTION_MAX: usize = 200;
pub const HOMEPAGE_MAX: usize = 200;
pub const REDIRECT_PATH_MAX: usize = 100;
/// Registered https redirects one app may have.
pub const REDIRECT_URIS_MAX: usize = 5;

fn view(app: &developer_apps::DeveloperApp) -> DeveloperApp {
    DeveloperApp {
        id: ids::to_text(app.id),
        client_id: app.client_id.clone(),
        name: app.name.clone(),
        description: app.description.clone(),
        homepage: app.homepage.clone(),
        scopes: app.scopes.clone(),
        device_sign_in: app.device_sign_in,
        redirect_path: app.redirect_path.clone(),
        redirect_uris: app.redirect_uris.clone(),
        created_at: views::time(app.created_at),
        updated_at: views::time(app.updated_at),
        revoked_at: app.revoked_at.map(views::time),
        revoked_reason: app.revoked_reason.clone(),
        blocked_scopes: app.blocked_scopes.clone(),
    }
}

/// An input, checked and tidied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub scopes: Vec<String>,
    pub device_sign_in: bool,
    pub redirect_path: Option<String>,
    /// As `app::https_redirect` writes them, so the sign-in compares the same form.
    pub redirect_uris: Vec<String>,
}

impl Checked {
    fn fields(&self) -> AppFields<'_> {
        AppFields {
            name: &self.name,
            description: self.description.as_deref(),
            homepage: self.homepage.as_deref(),
            scopes: &self.scopes,
            device_sign_in: self.device_sign_in,
            redirect_path: self.redirect_path.as_deref(),
            redirect_uris: &self.redirect_uris,
        }
    }
}

/// Trimmed text, `None` when empty.
fn optional(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|t| !t.is_empty())
}

/// A homepage: `https://` with a host, no user name or password, at most 200 characters.
fn homepage_ok(raw: &str) -> bool {
    raw.chars().count() <= HOMEPAGE_MAX
        && reqwest::Url::parse(raw).is_ok_and(|u| {
            u.scheme() == "https"
                && u.host_str().is_some_and(|h| !h.is_empty())
                && u.username().is_empty()
                && u.password().is_none()
        })
}

/// A loopback redirect path: `/` and up to 99 of `A-Za-z0-9-._~/`, with no `//` or `..`, so the
/// path compared at sign-in is exactly what was registered (`Url` would tidy those away).
fn redirect_path_ok(raw: &str) -> bool {
    raw.starts_with('/')
        && raw.len() <= REDIRECT_PATH_MAX
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/'))
        && !raw.contains("//")
        && !raw.contains("..")
}

/// Checks an app's settings the way the consent and activate pages rely on: a name that can't
/// hide or reorder characters (as other names people choose), a description, an https homepage,
/// known scopes, and at least one way to sign in.
pub fn check(input: &DeveloperAppInput) -> ApiResult<Checked> {
    let name = input.name.trim();
    let len = name.chars().count();
    if !(NAME_MIN..=NAME_MAX).contains(&len) || text::has_unsafe(name, false) {
        return Err(bad(
            "bad_app_name",
            "App names must be 2 to 40 characters, without hidden or control characters.",
        ));
    }
    let description = optional(input.description.as_deref());
    if description
        .is_some_and(|d| d.chars().count() > DESCRIPTION_MAX || text::has_unsafe(d, false))
    {
        return Err(bad(
            "bad_app_description",
            "Descriptions can be up to 200 characters, on one line.",
        ));
    }
    let homepage = optional(input.homepage.as_deref());
    if homepage.is_some_and(|h| !homepage_ok(h)) {
        return Err(bad(
            "bad_homepage",
            "The homepage must be an https:// URL of up to 200 characters.",
        ));
    }
    let bad_scopes = || {
        bad(
            "bad_scopes",
            "Choose at least one scope: sets.emotes, channels.active_set, editors.read or cosmetics.select.",
        )
    };
    if input.scopes.len() > app_auth::offered_scopes().count() {
        return Err(bad_scopes());
    }
    // In the order the consent page lists them, each once.
    let scopes: Vec<String> = app_auth::offered_scopes()
        .filter(|s| input.scopes.iter().any(|id| id == s.id))
        .map(|s| s.id.to_owned())
        .collect();
    if scopes.is_empty()
        || input
            .scopes
            .iter()
            .any(|id| app_auth::offered_scope(id).is_none())
    {
        return Err(bad_scopes());
    }
    let redirect_path = optional(input.redirect_path.as_deref());
    if redirect_path.is_some_and(|p| !redirect_path_ok(p)) {
        return Err(bad(
            "bad_redirect_path",
            "The redirect path must start with / and use only letters, digits and - . _ ~ /.",
        ));
    }
    // Counted before any of them is read: parsing and comparing them is the work.
    let listed = input.redirect_uris.as_deref().unwrap_or_default();
    if listed.len() > REDIRECT_URIS_MAX {
        return Err(bad(
            "bad_redirect_uris",
            "An app can have up to 5 redirect URIs.",
        ));
    }
    let mut redirect_uris: Vec<String> = Vec::new();
    for raw in listed {
        let url = app_auth::https_redirect(raw.trim()).ok_or_else(|| {
            bad(
                "bad_redirect_uris",
                "Redirect URIs must be https:// addresses on a domain name (not an IP address or \
                 localhost), without a username, password or #fragment, up to 300 characters.",
            )
        })?;
        if !redirect_uris.iter().any(|u| u == url.as_str()) {
            redirect_uris.push(url.to_string());
        }
    }
    let device_sign_in = input.device_sign_in.unwrap_or(false);
    if !device_sign_in && redirect_path.is_none() && redirect_uris.is_empty() {
        return Err(bad(
            "no_sign_in_method",
            "Turn on device sign-in, or set a redirect path or a redirect URI, or nobody can \
             sign in.",
        ));
    }
    Ok(Checked {
        name: name.to_owned(),
        description: description.map(str::to_owned),
        homepage: homepage.map(str::to_owned),
        scopes,
        device_sign_in,
        redirect_path: redirect_path.map(str::to_owned),
        redirect_uris,
    })
}

/// The letter of "cyex" that a letter passes for, or the letter itself. Styled, full-width and
/// accented forms are plain letters by then.
fn passes_for(c: char) -> char {
    match c {
        // Cyrillic es, final and lunate sigma, small capital C.
        '\u{441}' | '\u{3c2}' | '\u{1d04}' => 'c',
        // Cyrillic u and straight u, Greek gamma and (as a capital) upsilon, small capital Y.
        '\u{443}' | '\u{4af}' | '\u{3b3}' | '\u{3c5}' | '\u{28f}' => 'y',
        // Cyrillic ie and Ukrainian ie, Greek epsilon, open e, small capital E.
        '\u{435}' | '\u{454}' | '\u{3b5}' | '\u{25b}' | '\u{1d07}' | '3' => 'e',
        // Cyrillic ha, Greek chi.
        '\u{445}' | '\u{3c7}' => 'x',
        c => c,
    }
}

/// Whether a name reads as cyex's own. It is compared the way it looks: styled letters and accents
/// are folded, look-alike letters read as what they pass for, signs part words. Ours counts
/// anywhere in one word, and across words when it is made of whole ones ("c y e x"), not when it
/// ends one word and begins the next ("Fancy Explorer"). One letter we don't know still reads as
/// the missing one when it stands among ours in a word that mixes scripts; a word in a single
/// script is just a word.
fn reads_as_ours(name: &str) -> bool {
    const OURS: [char; 4] = ['c', 'y', 'e', 'x'];
    let real = |s: Script| !matches!(s, Script::Common | Script::Inherited | Script::Unknown);
    let mut words: Vec<Vec<(char, Script)>> = vec![Vec::new()];
    for c in name
        .chars()
        .flat_map(char::to_lowercase)
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
    {
        if !c.is_alphanumeric() {
            words.push(Vec::new());
        } else if let Some(word) = words.last_mut() {
            word.push((passes_for(c), c.script()));
        }
    }
    // Every letter, with whether its word starts and ends there.
    let letters: Vec<(char, bool, bool)> = words
        .iter()
        .flat_map(|w| {
            w.iter()
                .enumerate()
                .map(|(i, (c, _))| (*c, i == 0, i + 1 == w.len()))
        })
        .collect();
    let within = words
        .iter()
        .flat_map(|w| w.windows(OURS.len()))
        .any(|w| w.iter().map(|(c, _)| *c).eq(OURS));
    let across = letters.windows(OURS.len()).any(|w| {
        w.iter().map(|(c, _, _)| *c).eq(OURS)
            && w.first().is_some_and(|(_, starts, _)| *starts)
            && w.last().is_some_and(|(_, _, ends)| *ends)
    });
    within
        || across
        || words.iter().flat_map(|w| w.windows(OURS.len())).any(|w| {
            let mut strange = w.iter().zip(OURS).filter(|((c, _), ours)| c != ours);
            match (strange.next(), strange.next()) {
                (Some(((_, script), _)), None) => {
                    real(*script) && w.iter().any(|(_, s)| real(*s) && s != script)
                }
                _ => false,
            }
        })
}

/// Refuses a new name that reads as cyex's own; an app that has it keeps it.
fn name_is_free(name: &str, before: Option<&str>) -> ApiResult<()> {
    if before != Some(name) && reads_as_ours(name) {
        return Err(bad(
            "bad_app_name",
            "App names can't include cyex, so nobody takes an app for one of ours.",
        ));
    }
    Ok(())
}

/// Website only: a token can't register or change the apps that sign people in.
fn website_only(caller: &Caller) -> ApiResult<()> {
    if caller.via != Via::Cookie || caller.app_client.is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "website_only",
            "Use cyex.tv to manage your apps.",
        ));
    }
    Ok(())
}

/// `app_revoked` for a change to an app staff revoked.
fn not_revoked(app: &developer_apps::DeveloperApp) -> ApiResult<()> {
    if app.revoked_at.is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "app_revoked",
            "Staff revoked this app, so it can't be changed or deleted.",
        ));
    }
    Ok(())
}

/// `app_scope_blocked` when `scopes` has one staff took from an app of this account, unless the
/// app has it already (`before`).
fn scopes_are_free(scopes: &[String], before: &[String], blocked: &[String]) -> ApiResult<()> {
    match scopes
        .iter()
        .find(|s| blocked.contains(s) && !before.contains(s))
    {
        Some(scope) => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "app_scope_blocked",
            format!("Staff took {scope} away from one of your apps, so you can't add it."),
        )),
        None => Ok(()),
    }
}

fn audit_value(c: &Checked) -> serde_json::Value {
    json!({
        "name": c.name,
        "description": c.description,
        "homepage": c.homepage,
        "scopes": c.scopes,
        "device_sign_in": c.device_sign_in,
        "redirect_path": c.redirect_path,
        "redirect_uris": c.redirect_uris,
    })
}

fn audit_of(app: &developer_apps::DeveloperApp) -> serde_json::Value {
    json!({
        "name": app.name,
        "description": app.description,
        "homepage": app.homepage,
        "scopes": app.scopes,
        "device_sign_in": app.device_sign_in,
        "redirect_path": app.redirect_path,
        "redirect_uris": app.redirect_uris,
    })
}

/// The caller's apps, oldest first.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<Vec<DeveloperApp>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    Ok(developer_apps::list(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .iter()
        .map(view)
        .collect())
}

fn changes_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited_as(
        state,
        AccountLimit::Prefs,
        &ids::to_text(caller.account_id),
        caller.account_id,
        "Too many changes. Try again later.",
    )
}

/// Registers an app for the caller.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    input: &DeveloperAppInput,
) -> ApiResult<DeveloperApp> {
    website_only(caller)?;
    let checked = check(input)?;
    name_is_free(&checked.name, None)?;
    changes_limited(state, caller)?;
    let client_id = app_auth::new_client_id();
    debug_assert!(client_id.starts_with(CLIENT_ID_PREFIX));
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !crate::catalog::holds(&mut tx, caller, permissions::APPS_REGISTER).await? {
        return Err(forbidden(
            "You can't register new apps. Apps you already have keep working.",
        ));
    }
    let (revoked, blocked) = developer_apps::owner_holds(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?;
    if revoked {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "app_revoked",
            "Staff revoked one of your apps, so you can't register new ones.",
        ));
    }
    scopes_are_free(&checked.scopes, &[], &blocked)?;
    let made = developer_apps::create(
        &mut tx,
        caller.account_id,
        &client_id,
        &checked.fields(),
        MAX_APPS,
    )
    .await
    .map_err(db_error)?
    .ok_or_else(|| {
        ApiError::limit(
            "too_many_apps",
            "You've reached the limit of 5 apps. Delete one first.",
            MAX_APPS.unsigned_abs(),
            MAX_APPS.unsigned_abs(),
        )
    })?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "account.app_created",
            "developer_app",
            &ids::to_text(made.id),
        )
        .change(
            None,
            Some(json!({ "client_id": made.client_id, "app": audit_value(&checked) })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&made))
}

/// Changes one of the caller's apps. `not_found` when it isn't theirs.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &DeveloperAppInput,
) -> ApiResult<DeveloperApp> {
    website_only(caller)?;
    let id = ids::from_text(id.trim()).ok_or_else(crate::errors::not_found)?;
    changes_limited(state, caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = developer_apps::get_owned(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?
        .ok_or_else(crate::errors::not_found)?;
    not_revoked(&before)?;
    let mut input = input.clone();
    input.device_sign_in = input.device_sign_in.or(Some(before.device_sign_in));
    let checked = check(&input)?;
    name_is_free(&checked.name, Some(&before.name))?;
    let (_, blocked) = developer_apps::owner_holds(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?;
    scopes_are_free(&checked.scopes, &before.scopes, &blocked)?;
    let after = developer_apps::update(&mut tx, caller.account_id, id, &checked.fields())
        .await
        .map_err(db_error)?
        .ok_or_else(crate::errors::not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("account.app_updated", "developer_app", &ids::to_text(id))
            .change(Some(audit_of(&before)), Some(audit_value(&checked))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&after))
}

/// Deletes one of the caller's apps, signing out everyone it signed in. False when it isn't
/// theirs or is gone already.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    website_only(caller)?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(false);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if let Some(app) = developer_apps::get_owned(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?
        .filter(developer_apps::DeveloperApp::held)
    {
        not_revoked(&app)?;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "app_limited",
            "Staff took scopes from this app, so it can't be deleted.",
        ));
    }
    let gone = developer_apps::delete(&mut tx, caller.account_id, id)
        .await
        .map_err(db_error)?;
    if let Some(app) = &gone {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("account.app_deleted", "developer_app", &ids::to_text(id)).change(
                Some(json!({ "client_id": app.client_id, "app": audit_of(app) })),
                None,
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(gone.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> DeveloperAppInput {
        DeveloperAppInput {
            name: "  Chat tool ".to_owned(),
            description: Some(" ".to_owned()),
            homepage: None,
            scopes: vec!["cosmetics.select".to_owned(), "sets.emotes".to_owned()],
            device_sign_in: Some(true),
            redirect_path: None,
            redirect_uris: None,
        }
    }

    fn code(r: ApiResult<Checked>) -> &'static str {
        r.unwrap_err().code
    }

    #[test]
    fn a_good_app_is_tidied() {
        let c = check(&input()).unwrap();
        assert_eq!(c.name, "Chat tool");
        assert_eq!(c.description, None);
        // In the consent page's order.
        assert_eq!(c.scopes, vec!["sets.emotes", "cosmetics.select"]);
    }

    #[test]
    fn names_that_read_as_ours_are_refused() {
        for name in [
            "cyex",
            "CYEX.tv",
            "C y e x helper",
            "c y e x",
            "cy ex",
            "My c-y-e-x bot",
            "cyex-tv helper",
            "mycyexbot",
            "\u{441} y \u{435} x",
            "\u{441}\u{443}\u{435}\u{445} login",
            "cy3x",
            // Look-alike letters of other scripts, and small capitals.
            "cy\u{454}x",
            "cy\u{3b5}x",
            "\u{1d04}\u{28f}\u{1d07}x",
            "c\u{28f}ex",
            "\u{3f9}\u{3a5}\u{395}\u{3a7} bot",
            // Styled, circled, full-width and accented.
            "\u{1d41c}\u{1d432}\u{1d41e}\u{1d431}",
            "\u{24d2}\u{24e8}\u{24d4}\u{24e7} chat",
            "\u{ff23}\u{ff39}\u{ff25}\u{ff38}",
            "\u{e7}\u{fd}\u{e9}x",
            "cye\u{301}x",
            // One letter not on the list, in a word that mixes scripts.
            "cy\u{511}x bot",
            "\u{441}y\u{435}\u{3be}",
        ] {
            assert!(name_is_free(name, None).is_err(), "{name}");
        }
        for name in [
            "Susgeebot",
            "Cyprus Explorer",
            // Ours only where one word ends and the next begins.
            "Fancy Explorer",
            "Spicy Extras",
            "Legacy Ex",
            "Cy Export",
            "Émotes à la carte",
            "Łódź chat",
            // "Fuss" in Russian: every letter but one passes for ours, in one script.
            "Суета",
            "Суета bot",
            "Привет, чат",
            "Ευχές",
            "絵文字ヘルパー",
            "이모트 봇",
            "مساعد الدردشة",
            "Cye 日本語",
        ] {
            assert!(name_is_free(name, None).is_ok(), "{name}");
        }
        assert!(name_is_free("cyex helper", Some("cyex helper")).is_ok());
        assert!(name_is_free("cyex login", Some("cyex helper")).is_err());
    }

    #[test]
    fn names_are_checked_like_other_names() {
        for bad_name in ["x", &"x".repeat(41), "a\u{202e}b", "a\u{200b}bc", "a\nb"] {
            let mut i = input();
            i.name = bad_name.to_owned();
            assert_eq!(code(check(&i)), "bad_app_name", "{bad_name:?}");
        }
        let mut i = input();
        i.name = "Émote helper 2".to_owned();
        assert!(check(&i).is_ok());
    }

    #[test]
    fn descriptions_and_homepages() {
        let mut i = input();
        i.description = Some("d".repeat(201));
        assert_eq!(code(check(&i)), "bad_app_description");
        for bad_url in [
            "http://example.com",
            "https://",
            "https://user:pw@example.com",
            "javascript:alert(1)",
            "example.com",
        ] {
            let mut i = input();
            i.homepage = Some(bad_url.to_owned());
            assert_eq!(code(check(&i)), "bad_homepage", "{bad_url}");
        }
        let mut i = input();
        i.homepage = Some("https://example.com/tool".to_owned());
        assert!(check(&i).is_ok());
    }

    #[test]
    fn scopes_must_be_known() {
        for scopes in [
            vec![],
            vec!["made.up".to_owned()],
            vec!["sets.emotes".to_owned(), "x".to_owned()],
            // Not for developer apps.
            vec!["sets.emotes".to_owned(), "emotes.favorites".to_owned()],
        ] {
            let mut i = input();
            i.scopes = scopes;
            assert_eq!(code(check(&i)), "bad_scopes");
        }
    }

    /// Parsing and comparing are the work, so a long list is turned away by its length.
    #[test]
    fn long_lists_are_refused_unread() {
        let mut i = input();
        i.scopes = vec!["sets.emotes".to_owned(); 5];
        assert_eq!(code(check(&i)), "bad_scopes");
        let mut i = input();
        i.redirect_uris = Some(vec!["https://bot.example.com/cb".to_owned(); 6]);
        assert_eq!(code(check(&i)), "bad_redirect_uris");
    }

    #[test]
    fn a_scope_staff_took_away_cannot_come_back() {
        let s = |list: &[&str]| -> Vec<String> { list.iter().map(|x| (*x).to_owned()).collect() };
        let blocked = s(&["sets.emotes"]);
        let err = scopes_are_free(&s(&["sets.emotes"]), &[], &blocked).unwrap_err();
        assert_eq!(err.code, "app_scope_blocked");
        assert!(scopes_are_free(&s(&["cosmetics.select"]), &[], &blocked).is_ok());
        // Another app that has it already keeps it.
        assert!(scopes_are_free(&s(&["sets.emotes"]), &s(&["sets.emotes"]), &blocked).is_ok());
    }

    #[test]
    fn redirect_paths_and_sign_in_methods() {
        for ok in ["/callback", "/oauth/done", "/a-b_c.d~e"] {
            assert!(redirect_path_ok(ok), "{ok}");
        }
        for bad_path in [
            "callback",
            "/a//b",
            "/a/../b",
            "/a?b",
            "/a#b",
            "/a b",
            &format!("/{}", "a".repeat(100)),
        ] {
            assert!(!redirect_path_ok(bad_path), "{bad_path}");
        }
        let mut i = input();
        i.device_sign_in = Some(false);
        assert_eq!(code(check(&i)), "no_sign_in_method");
        i.redirect_path = Some("/callback".to_owned());
        assert!(check(&i).is_ok());
    }

    #[test]
    fn https_redirect_uris() {
        let mut i = input();
        i.device_sign_in = Some(false);
        i.redirect_uris = Some(vec![
            " https://Bot.example.com/cb ".to_owned(),
            "https://bot.example.com/cb".to_owned(),
            "https://bot.example.com/cb?x=1".to_owned(),
        ]);
        // Stored parsed, once each; a query is its own redirect.
        assert_eq!(
            check(&i).unwrap().redirect_uris,
            vec![
                "https://bot.example.com/cb",
                "https://bot.example.com/cb?x=1"
            ]
        );
        for bad_uri in [
            "http://bot.example.com/cb",
            "https://127.0.0.1/cb",
            "https://localhost/cb",
            "https://bot.example.com/cb#x",
            "https://u:p@bot.example.com/cb",
        ] {
            let mut i = input();
            i.redirect_uris = Some(vec![bad_uri.to_owned()]);
            assert_eq!(code(check(&i)), "bad_redirect_uris", "{bad_uri}");
        }
        let mut i = input();
        i.redirect_uris = Some(
            (0..6)
                .map(|n| format!("https://bot.example.com/{n}"))
                .collect(),
        );
        assert_eq!(code(check(&i)), "bad_redirect_uris");
    }
}
