//! Request timeouts: a request that hasn't produced its answer in time is cut off with `504
//! timeout`, so a stuck database or storage call can't hold a connection for ever. Most routes get
//! 30 seconds, the routes that read an uploaded file (and process it) 5 minutes, and the
//! live-update socket none (it is open for as long as the page is). Nothing here streams a
//! response body, so the limit covers the whole answer; if a streaming route is added, list it in
//! [`limit_for`] as unlimited.

use std::time::Duration;

use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use cyex_tv_shared::error::ApiError;

pub const DEFAULT: Duration = Duration::from_secs(30);
pub const UPLOAD: Duration = Duration::from_secs(5 * 60);

/// How long a request may take; `None` for no limit.
pub fn limit_for(method: &Method, path: &str) -> Option<Duration> {
    if path == "/v1/gql/ws" {
        return None;
    }
    if method == Method::POST
        && matches!(
            path,
            "/v1/emotes" | "/v1/cosmetics/images" | "/v1/me/avatar"
        )
    {
        return Some(UPLOAD);
    }
    // Direct uploads: the presign, and the finalize that fetches the file and processes it.
    if method == Method::POST && path.starts_with("/v1/cosmetics/images/uploads") {
        return Some(UPLOAD);
    }
    Some(DEFAULT)
}

fn timed_out() -> Response {
    ApiError::new(
        StatusCode::GATEWAY_TIMEOUT,
        "timeout",
        "The request took too long. Please try again.",
    )
    .into_response()
}

/// Runs `next` for at most `limit`.
pub async fn run(request: Request, next: Next, limit: Option<Duration>) -> Response {
    match limit {
        Some(limit) => tokio::time::timeout(limit, next.run(request))
            .await
            .unwrap_or_else(|_| timed_out()),
        None => next.run(request).await,
    }
}

pub async fn middleware(request: Request, next: Next) -> Response {
    let limit = limit_for(request.method(), request.uri().path());
    run(request, next, limit).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn limits_by_route() {
        assert_eq!(limit_for(&Method::GET, "/v1/sets/abc"), Some(DEFAULT));
        assert_eq!(limit_for(&Method::POST, "/v1/gql"), Some(DEFAULT));
        for path in [
            "/v1/emotes",
            "/v1/cosmetics/images",
            "/v1/me/avatar",
            "/v1/cosmetics/images/uploads",
            "/v1/cosmetics/images/uploads/abc/finalize",
        ] {
            assert_eq!(limit_for(&Method::POST, path), Some(UPLOAD), "{path}");
        }
        // Offline screens (ADR 0093): the API never reads those bytes.
        assert_eq!(
            limit_for(&Method::POST, "/v1/me/offline-screen/uploads/abc/finalize"),
            Some(DEFAULT)
        );
        // Reading the same paths is an ordinary request.
        assert_eq!(limit_for(&Method::GET, "/v1/emotes"), Some(DEFAULT));
        assert_eq!(limit_for(&Method::GET, "/v1/gql/ws"), None);
    }

    fn slow_app(limit: Option<Duration>) -> Router {
        Router::new()
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    "done"
                }),
            )
            .layer(axum::middleware::from_fn(move |request, next| {
                run(request, next, limit)
            }))
    }

    #[tokio::test]
    async fn a_slow_request_is_cut_off_with_a_clear_answer() {
        let response = slow_app(Some(Duration::from_millis(20)))
            .oneshot(Request::get("/slow").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"], "timeout", "{body}");
    }

    #[tokio::test]
    async fn requests_in_time_and_unlimited_ones_pass() {
        for limit in [Some(Duration::from_secs(5)), None] {
            let response = slow_app(limit)
                .oneshot(Request::get("/slow").body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
    }
}
