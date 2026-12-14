//! The website's visit beacon (ADR 0072): one anonymous count per visitor and day.

use axum::Extension;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::limits::ClientIp;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(visit))
}

/// Sent once by each page load of the website. Counted once a day per visitor, from a hash of
/// the address and user agent with a salt that is thrown away with the day; only the daily total
/// is kept, and no cookie is read or set. Requests from anywhere but the site's pages (other
/// origins, browser extensions, scripts) and bots are not counted. Always answers 204.
#[utoipa::path(
    post,
    path = "/v1/visit",
    tag = "visits",
    responses((status = 204, description = "Seen; counted or not, nothing is said."))
)]
async fn visit(
    State(state): State<AppState>,
    ip: Option<Extension<ClientIp>>,
    headers: HeaderMap,
) -> StatusCode {
    let ip = ip.map(|Extension(ip)| ip.0).unwrap_or_default();
    if let Err(err) = crate::stats::record_visit(&state, &headers, &ip, Utc::now()).await {
        tracing::warn!(error = %err.message, "counting a visit failed");
    }
    StatusCode::NO_CONTENT
}
