//! A worker whose picture process doesn't start. The program that starts it is set once for all jobs,
//! so this is a test program of its own. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it),
//! skips otherwise.
#![cfg(target_os = "linux")]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::World;
use cyex_tv_worker::make_process::{Maker, use_maker};
use cyex_tv_worker::{Outcome, avif_backfill};
use serde_json::json;

#[tokio::test]
async fn pictures_wait_for_their_process_and_other_jobs_go_on() {
    let Some(w) = World::new().await else {
        return;
    };
    let gone = Maker::new(PathBuf::from("/not/there"));
    // It says so in the log and doesn't stop the worker.
    gone.try_out().await;
    use_maker(gone);
    let pictures = w.queue_pictures().await;
    w.enqueue(avif_backfill::KIND, &json!({})).await;
    let (mut waiting, mut others) = (0, 0);
    while let Some((id, outcome)) = w.run(Duration::from_secs(60)).await {
        let job = w.job(id).await;
        if job.kind == avif_backfill::KIND {
            assert_eq!(outcome, Outcome::Done, "{job:?}");
            others += 1;
            continue;
        }
        assert_eq!(outcome, Outcome::Retrying, "{job:?}");
        let why = job.last_error.unwrap();
        assert!(why.contains("starting the program failed"), "{why}");
        waiting += 1;
    }
    assert_eq!(waiting, 4);
    assert!(others > 0);
    // None of them was made another way.
    assert_eq!(w.avatar_state(pictures.avatar).await.0, "processing");
    let keys = w.store.keys();
    assert!(
        keys.iter().all(|key| key.starts_with("originals/")),
        "{keys:?}"
    );
    w.db.close().await;
}
