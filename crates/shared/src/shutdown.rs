//! Graceful shutdown on Ctrl+C, or SIGTERM from Docker.

/// Resolves when the process is asked to stop.
pub async fn signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut sigterm) => {
                sigterm.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
    tracing::info!("shutdown signal received");
}

/// Runs `work` (a server finishing its in-flight requests) and gives up on it once `stop` has
/// fired and `deadline` has passed since. `None` means the deadline cut it off.
pub async fn within_deadline<F: std::future::Future>(
    work: F,
    stop: impl std::future::Future<Output = ()>,
    deadline: std::time::Duration,
) -> Option<F::Output> {
    tokio::select! {
        out = work => Some(out),
        () = async {
            stop.await;
            tokio::time::sleep(deadline).await;
        } => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::within_deadline;

    #[tokio::test]
    async fn work_that_finishes_in_time_is_kept() {
        let out = within_deadline(
            async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                7
            },
            async {},
            Duration::from_secs(5),
        )
        .await;
        assert_eq!(out, Some(7));
    }

    #[tokio::test]
    async fn work_still_running_at_the_deadline_is_cut_off() {
        let out = within_deadline(
            std::future::pending::<()>(),
            async {},
            Duration::from_millis(30),
        )
        .await;
        assert_eq!(out, None);
    }

    #[tokio::test]
    async fn the_deadline_waits_for_the_stop() {
        // No stop yet: slow work is not cut off by the deadline alone.
        let out = within_deadline(
            async {
                tokio::time::sleep(Duration::from_millis(60)).await;
                1
            },
            std::future::pending::<()>(),
            Duration::from_millis(10),
        )
        .await;
        assert_eq!(out, Some(1));
    }
}
