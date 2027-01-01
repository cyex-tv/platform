//! The memory of uploads on their way. The file of an upload stays in memory until the request is
//! answered, so all of them together have [`BUDGET`], counted as their bytes arrive: one that is
//! slow to come holds what it has sent and no more. An upload that finds no room waits for up to
//! [`WAIT`], then answers `503 busy`; one that hasn't arrived after [`ARRIVES_WITHIN`] is cut off
//! (`504 timeout`). Nothing has been stored by then, so the client just sends it again.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use cyex_tv_shared::error::{ApiError, ApiResult};
use futures_util::{Stream, TryStreamExt, stream};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::check_gate::{WAIT, busy};
use crate::state::AppState;
use crate::timeouts;

/// What all uploads on their way may keep together: about eight emotes or two badges of the largest
/// size, or hundreds of ordinary ones. The API's container has 512 MB. Its caches and the answers being built
/// take up to about 330 MB of it and the rest of the API some 50 MB, which leaves about as much as
/// this for checking a picture.
pub const BUDGET: usize = 64 * 1024 * 1024;
/// How long the whole form of an upload may take to arrive: 8 MB at 0.6 Mbit/s, a badge of
/// 24 MB at 1.7.
pub const ARRIVES_WITHIN: Duration = Duration::from_secs(2 * 60);
/// Bytes per permit.
const UNIT: usize = 1024;

/// The budget.
#[derive(Clone)]
pub struct UploadMemory {
    units: Arc<Semaphore>,
    wait: Duration,
}

impl UploadMemory {
    /// `bytes` for all uploads together; one that finds no room waits up to `wait` for it.
    pub fn new(bytes: usize, wait: Duration) -> Self {
        Self {
            units: Arc::new(Semaphore::new(bytes.div_ceil(UNIT))),
            wait,
        }
    }

    /// An upload's share, empty at first.
    pub fn share(&self) -> Share {
        Share {
            memory: self.clone(),
            bytes: AtomicUsize::new(0),
        }
    }
}

impl Default for UploadMemory {
    /// [`BUDGET`], or room for two of the largest files where the limits allow very large ones.
    fn default() -> Self {
        let largest = cyex_tv_media::config::MediaConfig::current().max_upload_bytes();
        Self::new(BUDGET.max(2 * largest), WAIT)
    }
}

/// What one upload holds of the budget, given back on drop.
pub struct Share {
    memory: UploadMemory,
    bytes: AtomicUsize,
}

impl Share {
    /// Counts `more` bytes of the upload, waiting for room; `busy` when there is none in time.
    pub async fn grow(&self, more: usize) -> ApiResult<()> {
        let had = self.bytes.load(Ordering::Relaxed);
        let units = (had + more).div_ceil(UNIT) - had.div_ceil(UNIT);
        let units = u32::try_from(units).unwrap_or(u32::MAX);
        match tokio::time::timeout(self.memory.wait, self.memory.units.acquire_many(units)).await {
            // Given back by `drop`.
            Ok(Ok(permit)) => permit.forget(),
            _ => return Err(busy()),
        }
        self.bytes.store(had + more, Ordering::Relaxed);
        Ok(())
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        let units = self.bytes.load(Ordering::Relaxed).div_ceil(UNIT);
        self.memory.units.add_permits(units);
    }
}

/// Reads the forms uploads come in under the budget and in time.
pub async fn middleware(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if !timeouts::takes_a_file(request.method(), request.uri().path()) {
        return next.run(request).await;
    }
    run(request, next, &state.limits.upload_memory, ARRIVES_WITHIN).await
}

/// Why a form wasn't read to its end.
type Refused = Arc<Mutex<Option<ApiError>>>;

/// Runs `next` with a body that counts in `memory` until the request is answered, and that ends
/// with an error when it hasn't arrived `within` that time.
pub async fn run(
    request: Request,
    next: Next,
    memory: &UploadMemory,
    within: Duration,
) -> Response {
    let share = Arc::new(memory.share());
    let refused = Refused::default();
    let until = Instant::now() + within;
    let request =
        request.map(|body| Body::from_stream(counted(body, share.clone(), refused.clone(), until)));
    let response = next.run(request).await;
    // The handler only knows that the form couldn't be read.
    let refused = refused
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    match refused {
        Some(err) if !response.status().is_success() => err.into_response(),
        _ => response,
    }
}

fn counted(
    body: Body,
    share: Arc<Share>,
    refused: Refused,
    until: Instant,
) -> impl Stream<Item = Result<Bytes, axum::Error>> + Send + 'static {
    let refuse = move |err: ApiError| {
        *refused.lock().unwrap_or_else(PoisonError::into_inner) = Some(err);
        axum::Error::new("the form was refused")
    };
    let state = (body.into_data_stream(), share, refuse);
    stream::try_unfold(state, move |(mut body, share, refuse)| async move {
        let next = async {
            let chunk = body.try_next().await?;
            if let Some(chunk) = &chunk {
                share.grow(chunk.len()).await.map_err(&refuse)?;
            }
            Ok::<_, axum::Error>(chunk)
        };
        let next = tokio::time::timeout_at(until, next).await;
        let chunk = next.unwrap_or_else(|_| Err(refuse(timeouts::too_slow())))?;
        Ok::<_, axum::Error>(chunk.map(|chunk| (chunk, (body, share, refuse))))
    })
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::StatusCode;
    use axum::http::header::RETRY_AFTER;
    use axum::routing::post;
    use futures_util::StreamExt;
    use tokio::sync::oneshot;
    use tokio::task::JoinHandle;
    use tower::ServiceExt;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    /// Sends a form to a route that reads all of it, as the upload routes do.
    async fn send(memory: UploadMemory, within: Duration, form: Body) -> Response {
        let read = post(|form: Bytes| async move { form.len().to_string() });
        let app: Router = Router::new()
            .route("/", read)
            .layer(axum::middleware::from_fn(
                move |request: Request, next: Next| {
                    let memory = memory.clone();
                    async move { run(request, next, &memory, within).await }
                },
            ));
        let request = Request::post("/").body(form).unwrap();
        app.oneshot(request).await.unwrap()
    }

    /// An upload that sends `first` bytes and then nothing. Returns once those were read.
    async fn slow(memory: &UploadMemory, first: usize) -> JoinHandle<Response> {
        let (read, reading) = oneshot::channel();
        let first = stream::once(async move { Ok::<_, axum::Error>(Bytes::from(vec![0; first])) });
        let rest = stream::once(async move {
            let _ = read.send(());
            std::future::pending().await
        });
        let form = Body::from_stream(first.chain(rest));
        let upload = tokio::spawn(send(memory.clone(), LONG, form));
        reading.await.unwrap();
        upload
    }

    #[tokio::test]
    async fn an_upload_holds_what_has_arrived_until_it_is_over() {
        let memory = UploadMemory::new(10 * UNIT, LONG);
        let upload = slow(&memory, 3 * UNIT + 1).await;
        assert_eq!(memory.units.available_permits(), 6);
        upload.abort();
        assert!(upload.await.is_err());
        assert_eq!(memory.units.available_permits(), 10);
        let all = Body::from(vec![0u8; 10 * UNIT]);
        let answered = send(memory.clone(), LONG, all).await;
        assert_eq!(answered.status(), StatusCode::OK);
        assert_eq!(memory.units.available_permits(), 10);
    }

    #[tokio::test]
    async fn slow_uploads_leave_room_for_others() {
        let memory = UploadMemory::new(100 * UNIT, Duration::from_millis(50));
        let mut slow_ones = Vec::new();
        for _ in 0..50 {
            slow_ones.push(slow(&memory, 100).await);
        }
        let rest = Body::from(vec![0u8; 50 * UNIT]);
        let other = send(memory.clone(), LONG, rest).await;
        assert_eq!(other.status(), StatusCode::OK);
        // Past the budget: told to come back, and the others go on.
        let more = Body::from(vec![0u8; 51 * UNIT]);
        let over = send(memory.clone(), LONG, more).await;
        assert_eq!(over.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(over.headers().contains_key(RETRY_AFTER));
        assert!(slow_ones.iter().all(|upload| !upload.is_finished()));
    }

    #[tokio::test]
    async fn an_upload_that_does_not_arrive_in_time_is_cut_off() {
        let memory = UploadMemory::new(10 * UNIT, LONG);
        let form = Body::from_stream(stream::pending::<Result<Bytes, axum::Error>>());
        let response = send(memory.clone(), Duration::from_millis(50), form).await;
        assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"], "timeout", "{body}");
        assert_eq!(memory.units.available_permits(), 10);
    }
}
