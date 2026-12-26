//! CORS for browsers calling `api.cyex.tv` from other origins.
//!
//! - **The site** (`CYEX_TV_SITE_URL`, `https://cyex.tv`): credentialed, every method the API has,
//!   so the website can call GraphQL and upload with the session cookie. Its writes still pass the
//!   Origin check (ADR 0009).
//! - **Anyone else:** the public reads only (`GET` of channels, sets and emotes, GraphQL queries over
//!   `GET`, and the personal-set, set and channel lookups), with `Access-Control-Allow-Origin: *` and no credentials, so chat clients running in
//!   other pages (the extension on twitch.tv) can read them. Nothing signed-in is offered to other
//!   origins: the cookie is `SameSite=Lax` and isn't sent anyway, and Bearer clients aren't browsers.
//! - **A public read that names no account** (no `Cookie`, no `Authorization`) gets that same
//!   `Access-Control-Allow-Origin: *` whoever asks, the site and requests without an `Origin`
//!   included, and no `Vary: origin`: one answer for every origin, so a shared cache (the CDN) can
//!   keep a single copy. Preflights are answered as before.
//! - **Any answer marked `Cache-Control: public`** gets that shared form too, even when the request
//!   carried a cookie and the site's `Origin`, so a cache that ignores `Vary: origin` can never
//!   keep the site-only headers (or the wildcard ones) for the wrong caller. Answers that depend on
//!   the caller are `private` and keep the per-origin headers.

use axum::extract::{Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_MAX_AGE,
    AUTHORIZATION, COOKIE, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::state::AppState;

const SITE_METHODS: &str = "GET, POST, OPTIONS";
const SITE_HEADERS: &str = "content-type, authorization";
const PUBLIC_METHODS: &str = "GET, HEAD, POST, OPTIONS";
const PUBLIC_HEADERS: &str = "content-type, if-none-match";
const EXPOSED: &str = "etag, retry-after, ratelimit-limit, ratelimit-remaining, ratelimit-reset, x-cyex-api-version, deprecation, sunset, link";
/// How long a browser may keep a preflight answer.
const MAX_AGE: &str = "600";

/// The public reads any origin may call.
pub fn is_public_read(method: &Method, path: &str) -> bool {
    let read = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
    (read
        && (path == "/v1/meta"
            || path.starts_with("/v1/channels/")
            || path.starts_with("/v1/users/")
            || path.starts_with("/v1/sets/")
            || path.starts_with("/v1/emotes/")
            || path.starts_with("/v1/offline-screens/")
            || path == "/v1/deck/badges"
            || path == "/v1/deck/badges/users"))
        // GraphQL queries over GET (persisted queries, ADR 0035): cookies are never read there.
        // A simple GET needs no preflight, so OPTIONS (which would open POST) stays closed.
        || (path == "/v1/gql" && matches!(*method, Method::GET | Method::HEAD))
        || (matches!(
            path,
            "/v1/personal-sets/lookup"
                | "/v1/sets/lookup"
                | "/v1/channels/lookup"
                | "/v1/users/lookup"
        ) && matches!(*method, Method::POST | Method::OPTIONS))
}

#[derive(Debug, PartialEq, Eq)]
enum Who {
    Site,
    Public,
    /// A public read that names no account: the same headers for every origin, and for none.
    Shared,
    None,
}

fn who(
    site_origin: &str,
    headers: &HeaderMap,
    method: &Method,
    path: &str,
    preflight: bool,
) -> Who {
    if !preflight
        && is_public_read(method, path)
        && !headers.contains_key(COOKIE)
        && !headers.contains_key(AUTHORIZATION)
    {
        return Who::Shared;
    }
    let Some(origin) = headers.get(ORIGIN).and_then(|v| v.to_str().ok()) else {
        return Who::None;
    };
    if origin == site_origin {
        Who::Site
    } else if is_public_read(method, path) {
        Who::Public
    } else {
        Who::None
    }
}

fn set(headers: &mut HeaderMap, name: axum::http::HeaderName, value: &str) {
    if let Ok(v) = HeaderValue::from_str(value) {
        headers.insert(name, v);
    }
}

fn decorate(headers: &mut HeaderMap, who: &Who, site_origin: &str, preflight: bool) {
    match who {
        Who::Site => {
            set(headers, ACCESS_CONTROL_ALLOW_ORIGIN, site_origin);
            set(headers, ACCESS_CONTROL_ALLOW_CREDENTIALS, "true");
            if preflight {
                set(headers, ACCESS_CONTROL_ALLOW_METHODS, SITE_METHODS);
                set(headers, ACCESS_CONTROL_ALLOW_HEADERS, SITE_HEADERS);
            }
        }
        Who::Public => {
            set(headers, ACCESS_CONTROL_ALLOW_ORIGIN, "*");
            if preflight {
                set(headers, ACCESS_CONTROL_ALLOW_METHODS, PUBLIC_METHODS);
                set(headers, ACCESS_CONTROL_ALLOW_HEADERS, PUBLIC_HEADERS);
            }
        }
        // Nothing here depends on the request's `Origin`, so the answer doesn't vary by it.
        Who::Shared => {
            set(headers, ACCESS_CONTROL_ALLOW_ORIGIN, "*");
            set(headers, ACCESS_CONTROL_EXPOSE_HEADERS, EXPOSED);
            return;
        }
        Who::None => return,
    }
    set(headers, ACCESS_CONTROL_EXPOSE_HEADERS, EXPOSED);
    if preflight {
        set(headers, ACCESS_CONTROL_MAX_AGE, MAX_AGE);
    }
    headers.append(VARY, HeaderValue::from_static("origin"));
}

/// What an answer gets, given who asked: an answer marked `public` is kept by shared caches
/// (the CDN), which may ignore `Vary: origin`, so it carries the wildcard headers whoever asked
/// and with or without a cookie, never credentials. Answers that depend on the caller stay
/// private and keep the per-origin headers.
fn for_answer(asked: Who, answer: &HeaderMap) -> Who {
    if crate::limits::is_shared(answer) {
        Who::Shared
    } else {
        asked
    }
}

pub async fn middleware(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let site_origin = state.auth.config().site_origin();
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let preflight = method == Method::OPTIONS
        && request
            .headers()
            .contains_key("access-control-request-method");
    let who = who(&site_origin, request.headers(), &method, &path, preflight);
    if preflight {
        let mut response = StatusCode::NO_CONTENT.into_response();
        decorate(response.headers_mut(), &who, &site_origin, true);
        return response;
    }
    let mut response = next.run(request).await;
    let who = for_answer(who, response.headers());
    decorate(response.headers_mut(), &who, &site_origin, false);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_reads_are_the_chat_client_routes() {
        assert!(is_public_read(&Method::GET, "/v1/channels/twitch/1"));
        assert!(is_public_read(&Method::GET, "/v1/sets/global"));
        assert!(is_public_read(&Method::GET, "/v1/emotes/x"));
        assert!(is_public_read(&Method::GET, "/v1/meta"));
        assert!(is_public_read(&Method::GET, "/v1/offline-screens/twitch/1"));
        assert!(is_public_read(&Method::GET, "/v1/deck/badges"));
        assert!(is_public_read(&Method::OPTIONS, "/v1/deck/badges/users"));
        assert!(is_public_read(&Method::POST, "/v1/personal-sets/lookup"));
        assert!(is_public_read(&Method::POST, "/v1/sets/lookup"));
        assert!(is_public_read(&Method::POST, "/v1/channels/lookup"));
        assert!(is_public_read(&Method::GET, "/v1/users/discord/1"));
        assert!(is_public_read(&Method::POST, "/v1/users/lookup"));
        assert!(is_public_read(&Method::GET, "/v1/gql"));
        assert!(!is_public_read(&Method::OPTIONS, "/v1/gql"));
        assert!(!is_public_read(&Method::POST, "/v1/gql"));
        assert!(!is_public_read(&Method::POST, "/v1/emotes"));
        assert!(!is_public_read(&Method::GET, "/v1/auth/twitch/login"));
    }

    const SITE: &str = "https://cyex.tv";

    fn request(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(*name, HeaderValue::from_static(value));
        }
        headers
    }

    fn answered(who: &Who, preflight: bool) -> HeaderMap {
        let mut headers = HeaderMap::new();
        decorate(&mut headers, who, SITE, preflight);
        headers
    }

    #[test]
    fn a_public_read_without_an_account_is_the_same_for_every_origin() {
        let get = Method::GET;
        let mut answers = Vec::new();
        for asked in [
            request(&[]),
            request(&[("origin", SITE)]),
            request(&[("origin", "https://www.twitch.tv")]),
        ] {
            for (method, path) in [
                (&get, "/v1/sets/global"),
                (&get, "/v1/channels/twitch/1"),
                (&get, "/v1/gql"),
                (&Method::POST, "/v1/sets/lookup"),
            ] {
                let who = who(SITE, &asked, method, path, false);
                assert_eq!(who, Who::Shared, "{method} {path}");
                answers.push(answered(&who, false));
            }
        }
        let first = &answers[0];
        assert_eq!(first[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert!(!first.contains_key(ACCESS_CONTROL_ALLOW_CREDENTIALS));
        assert!(!first.contains_key(VARY), "nothing varies by origin");
        assert!(
            first[ACCESS_CONTROL_EXPOSE_HEADERS]
                .to_str()
                .unwrap()
                .contains("etag")
        );
        assert!(answers.iter().all(|a| a == first));
    }

    #[test]
    fn a_public_answer_is_shared_whoever_asked_and_a_private_one_is_not() {
        let public = request(&[("cache-control", "public, max-age=30")]);
        let private = request(&[("cache-control", "private, max-age=30")]);
        for asked in [Who::Site, Who::Public, Who::None, Who::Shared] {
            let who = for_answer(asked, &public);
            assert_eq!(who, Who::Shared);
            let h = answered(&who, false);
            assert_eq!(h[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
            assert!(!h.contains_key(ACCESS_CONTROL_ALLOW_CREDENTIALS));
            assert!(!h.contains_key(VARY));
        }
        assert_eq!(for_answer(Who::Site, &private), Who::Site);
        assert_eq!(for_answer(Who::None, &HeaderMap::new()), Who::None);
        // A cookie and the site's Origin on a public read: the middleware picks Site, the
        // answer being public turns it into the shared one.
        let asked = request(&[("origin", SITE), ("cookie", "session=x")]);
        let picked = who(SITE, &asked, &Method::GET, "/v1/channels/twitch/1", false);
        assert_eq!(picked, Who::Site);
        assert_eq!(for_answer(picked, &public), Who::Shared);
        // Reads outside `is_public_read` (limits, events, the cosmetics catalog) are shared when
        // marked public, whatever the request carried; cosmetics for an account stays private.
        for path in [
            "/v1/limits",
            "/v1/events/launch",
            "/v1/cosmetics",
            "/v1/cosmetics/users",
        ] {
            for asked in [
                request(&[]),
                request(&[("origin", SITE)]),
                request(&[("origin", SITE), ("cookie", "session=x")]),
                request(&[("origin", "https://www.twitch.tv")]),
            ] {
                let who = who(SITE, &asked, &Method::GET, path, false);
                assert_eq!(for_answer(who, &public), Who::Shared, "{path}");
            }
            let signed_in = request(&[("origin", SITE), ("cookie", "session=x")]);
            let who = who(SITE, &signed_in, &Method::GET, path, false);
            assert_eq!(for_answer(who, &private), Who::Site, "{path}");
        }
    }

    #[test]
    fn requests_naming_an_account_and_preflights_are_answered_per_origin() {
        let get = Method::GET;
        let path = "/v1/sets/global";
        for credential in [("cookie", "session=x"), ("authorization", "Bearer x")] {
            // The site: credentialed, and the answer varies by origin.
            let asked = request(&[("origin", SITE), credential]);
            let who_site = who(SITE, &asked, &get, path, false);
            assert_eq!(who_site, Who::Site);
            let h = answered(&who_site, false);
            assert_eq!(h[ACCESS_CONTROL_ALLOW_ORIGIN], SITE);
            assert_eq!(h[ACCESS_CONTROL_ALLOW_CREDENTIALS], "true");
            assert_eq!(h[VARY], "origin");
            // Another origin: the public headers, varying by origin.
            let asked = request(&[("origin", "https://www.twitch.tv"), credential]);
            let who_other = who(SITE, &asked, &get, path, false);
            assert_eq!(who_other, Who::Public);
            let h = answered(&who_other, false);
            assert_eq!(h[ACCESS_CONTROL_ALLOW_ORIGIN], "*");
            assert_eq!(h[VARY], "origin");
            // No origin: no CORS headers at all.
            let who_none = who(SITE, &request(&[credential]), &get, path, false);
            assert_eq!(who_none, Who::None);
            assert!(answered(&who_none, false).is_empty());
        }
        // Preflights never take the shared answer.
        let options = Method::OPTIONS;
        let lookup = "/v1/sets/lookup";
        let from_site = request(&[("origin", SITE)]);
        assert_eq!(who(SITE, &from_site, &options, lookup, true), Who::Site);
        let other = request(&[("origin", "https://www.twitch.tv")]);
        let who_other = who(SITE, &other, &options, lookup, true);
        assert_eq!(who_other, Who::Public);
        let h = answered(&who_other, true);
        assert_eq!(h[ACCESS_CONTROL_ALLOW_METHODS], PUBLIC_METHODS);
        assert_eq!(h[VARY], "origin");
        assert_eq!(who(SITE, &request(&[]), &options, lookup, true), Who::None);
        // Anything but a public read is as before, with or without an account.
        let post = Method::POST;
        let gql = "/v1/gql";
        assert_eq!(who(SITE, &request(&[]), &post, gql, false), Who::None);
        let evil = request(&[("origin", "https://evil.example")]);
        assert_eq!(who(SITE, &evil, &post, gql, false), Who::None);
        assert_eq!(who(SITE, &from_site, &post, gql, false), Who::Site);
    }
}
