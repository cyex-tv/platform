//! Pictures made in a process of their own (ADR 0103), with the worker's real binary. What needs a
//! database runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.
#![cfg(target_os = "linux")]

mod common;

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use common::{World, gif, maker};
use cyex_tv_db::ids;
use cyex_tv_media::encode::{self, Profile, Sizes};
use cyex_tv_media::{AvatarRules, DOT, Limits, paint_avif};
use cyex_tv_shared::model::CosmeticKind;
use cyex_tv_worker::make_process::{Maker, use_maker};
use cyex_tv_worker::{JobError, Outcome, avatars, cosmetics, paint_avif as paint_avif_job};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::json;

const MINUTE: Duration = Duration::from_secs(60);

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 90, 255]))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

#[tokio::test]
async fn it_makes_the_files_the_worker_would_make() {
    let (still, moving) = (png(90, 60), gif(80, 4, 1));
    for (file, limits, sizes) in [
        // What the worker tries at its start.
        (DOT, Limits::emote(), Sizes::Emote),
        (still.as_slice(), Limits::emote_original(), Sizes::Emote),
        (moving.as_slice(), Limits::emote_original(), Sizes::Emote),
        (moving.as_slice(), AvatarRules::limits(), Sizes::Avatar),
        (moving.as_slice(), Limits::badge(), Sizes::Badge),
        (still.as_slice(), Limits::paint(), Sizes::Paint),
    ] {
        let here = encode::transcode_with(file, &limits, sizes.profile()).unwrap();
        let there = maker().files(file, limits, sizes).await.unwrap();
        assert!(!there.webp.is_empty());
        assert!(there.webp == here.webp, "{sizes:?}: other WebP files");
        assert!(there.avif == here.avif, "{sizes:?}: other AVIF files");
        assert_eq!(
            (there.canvas, there.frames, there.animated),
            (here.canvas, here.frames, here.animated)
        );
    }

    let (limits, stems) = (Limits::paint(), ["2x", "4x"]);
    let go_on = AtomicBool::new(false);
    let here = paint_avif::make(&moving, &limits, Profile::paint(), &stems, &go_on).unwrap();
    let there = maker().larger_avif(&moving, limits, &stems).await.unwrap();
    assert_eq!(there.len(), 2);
    assert!(there == here, "other AVIF files");
}

#[tokio::test]
async fn a_file_that_is_no_picture_fails_for_good_and_says_why() {
    let limits = Limits::emote_original();
    for file in [&b"<svg/>"[..], b"\x89PNG\r\n\x1a\nno", b""] {
        let why = encode::transcode_with(file, &limits, &Profile::EMOTE).unwrap_err();
        match maker().files(file, limits, Sizes::Emote).await {
            Err(JobError::Permanent(message)) => assert_eq!(message, why.to_string()),
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn a_picture_gets_no_more_memory_than_it_may_have() {
    let (file, limits) = (png(1000, 1000), Limits::emote_original());
    let small = maker().with_memory(48 << 20);
    assert!(small.files(&file, limits, Sizes::Emote).await.is_err());
    // With room enough it is made.
    assert!(maker().files(&file, limits, Sizes::Emote).await.is_ok());
}

#[tokio::test]
async fn without_its_program_the_fault_is_ours() {
    let gone = Maker::new(PathBuf::from("/not/there"));
    let made = gone.files(DOT, Limits::emote(), Sizes::Emote).await;
    assert!(matches!(made, Err(JobError::Retry(_))), "{made:?}");
}

#[tokio::test]
async fn every_job_that_makes_pictures_works_through_a_process() {
    let Some(w) = World::new().await else {
        return;
    };
    use_maker(maker());
    let pictures = w.queue_pictures().await;
    for _ in 0..4 {
        let (id, outcome) = w.run(MINUTE).await.unwrap();
        let job = w.job(id).await;
        assert_eq!(outcome, Outcome::Done, "{job:?}");
    }
    let emote = w.emote_files(pictures.emote).await;
    for name in ["1x.webp", "4x.webp", "1x_static.webp"] {
        assert!(emote.iter().any(|file| file == name), "{emote:?}");
    }
    assert_eq!(w.avatar_state(pictures.avatar).await.0, "ready");
    let badge = w.cosmetic_files(pictures.badge).await;
    assert!(badge.iter().any(|file| file == "512.webp"), "{badge:?}");
    let paint = w.cosmetic_files(pictures.paint).await;
    assert_eq!(paint, ["2x.webp", "4x.webp", "2x.avif", "4x.avif"]);
    w.db.close().await;
}

#[tokio::test]
async fn a_profile_picture_that_does_not_decode_says_so() {
    let Some(w) = World::new().await else {
        return;
    };
    use_maker(maker());
    let avatar = w.avatar(b"\x89PNG\r\n\x1a\nno".to_vec()).await;
    let payload = json!({ "avatar_id": ids::to_text(avatar) });
    w.enqueue(avatars::TRANSCODE, &payload).await;
    assert_eq!(w.run(MINUTE).await.unwrap().1, Outcome::Failed);
    let (state, error) = w.avatar_state(avatar).await;
    let error = error.unwrap();
    assert_eq!(state, "failed");
    assert!(error.starts_with("the image doesn't decode"), "{error}");
    w.db.close().await;
}

/// How many processes were started with `word` in their arguments and still run.
fn running(word: &str) -> usize {
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .filter(|arguments| String::from_utf8_lossy(arguments).contains(word))
        .count()
}

async fn wait_for(word: &str, count: usize) {
    let started = Instant::now();
    while running(word) != count {
        assert!(started.elapsed() < Duration::from_secs(20), "{count}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_picture_that_is_too_slow_twice_fails_and_takes_its_process_along() {
    let Some(w) = World::new().await else {
        return;
    };
    use_maker(maker());
    let badge = w.cosmetic(CosmeticKind::Badge, gif(512, 60, 5)).await;
    // A limit no other picture has, to know its process by.
    let payload = json!({ "image_id": ids::to_text(badge), "limits": { "max_bytes": 7_654_321 } });
    w.enqueue(cosmetics::KIND, &payload).await;
    for want in [Outcome::Retrying, Outcome::Failed] {
        let (done, ()) = tokio::join!(
            w.run(Duration::from_millis(1500)),
            wait_for("\"max_bytes\":7654321", 1)
        );
        assert_eq!(done.unwrap().1, want);
        wait_for("\"max_bytes\":7654321", 0).await;
        w.make_due().await;
    }
    assert!(w.cosmetic_files(badge).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn a_worker_that_stops_ends_the_process_and_puts_the_paint_back() {
    let Some(w) = World::new().await else {
        return;
    };
    use_maker(maker());
    let paint = w.large_paint(gif(512, 60, 6)).await;
    let payload = json!({ "image_id": ids::to_text(paint), "limits": { "max_bytes": 7_654_322 } });
    let job = w.enqueue(paint_avif_job::KIND, &payload).await;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let handlers = cyex_tv_worker::paint_avif_handlers();
    let lane = tokio::spawn(paint_avif_job::lane(w.ctx.clone(), handlers, stopped));
    wait_for("\"max_bytes\":7654322", 1).await;
    stop.send(true).unwrap();
    lane.await.unwrap();
    wait_for("\"max_bytes\":7654322", 0).await;
    let after = w.job(job).await;
    assert_eq!((after.state.as_str(), after.attempts), ("queued", 0));
    w.db.close().await;
}
