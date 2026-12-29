//! Health checks for Docker and the tunnel.

use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use cyex_tv_shared::error::{ApiError, ApiResult, ErrorBody};
use cyex_tv_shared::model::Health;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(ready))
        .routes(routes!(get_meta))
}

/// How long one look at the database answers `GET /health/ready`: anyone may ask it, as often as
/// they like.
const READY_FOR: Duration = Duration::from_secs(1);

/// The last look at the database: when, and whether it was there.
#[derive(Default)]
pub struct Ready(tokio::sync::Mutex<Option<(Instant, bool)>>);

impl Ready {
    /// Whether the database is there. Those who ask while it is looked at wait for that answer.
    async fn check(&self, db: &sqlx::PgPool) -> bool {
        let mut last = self.0.lock().await;
        if let Some((at, up)) = *last
            && at.elapsed() < READY_FOR
        {
            return up;
        }
        let found = cyex_tv_db::ping(db).await;
        if let Err(err) = &found {
            tracing::warn!(error = %err, "database not ready");
        }
        *last = Some((Instant::now(), found.is_ok()));
        found.is_ok()
    }
}

/// The process is up.
#[utoipa::path(
    get,
    path = "/health",
    tag = "system",
    responses((status = 200, description = "The service is running.", body = Health))
)]
async fn health() -> Json<Health> {
    Json(Health {
        status: "ok".to_owned(),
    })
}

/// The service can reach its database.
#[utoipa::path(
    get,
    path = "/health/ready",
    tag = "system",
    responses(
        (status = 200, description = "Service is ready.", body = Health),
        (status = 503, description = "The database isn't reachable.", body = ErrorBody)
    )
)]
async fn ready(State(state): State<AppState>) -> ApiResult<Json<Health>> {
    if !state.ready.check(&state.db).await {
        return Err(ApiError::unavailable("The database isn't reachable."));
    }
    Ok(Json(Health {
        status: "ok".to_owned(),
    }))
}

/// The API's version, build, where its limits are published, and what is deprecated with the
/// sunset date of each (ADR 0027 for the first one). The GraphQL `meta` query answers the same.
/// Every answer of the API also carries `X-Cyex-Api-Version`.
#[utoipa::path(
    get,
    path = "/v1/meta",
    tag = "system",
    responses((status = 200, description = "Version, build, limits link, and deprecations.", body = crate::meta::ApiMeta))
)]
async fn get_meta() -> (
    [(axum::http::HeaderName, &'static str); 1],
    Json<crate::meta::ApiMeta>,
) {
    (
        [(axum::http::header::CACHE_CONTROL, "public, max-age=60")],
        Json(crate::meta::meta()),
    )
}
