//! Pictures checked in a process of their own (ADR 0103), with the API's real binary.
#![cfg(target_os = "linux")]

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use axum::http::StatusCode;
use bytes::Bytes;
use cyex_tv_api::check_gate::CheckGate;
use cyex_tv_api::check_process::{COMMAND, Checker, Sizes};
use cyex_tv_media::{AvatarRules, Limits, MediaError};
use cyex_tv_sandbox::reader::Reader;
use image::codecs::gif::GifEncoder;
use image::{Delay, Frame, ImageFormat, Rgba, RgbaImage};

/// The API's real binary.
fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cyex-tv-api"))
}

fn checker() -> Checker {
    Checker::new(program())
}

fn gate() -> CheckGate {
    CheckGate::new(1, Duration::from_secs(20)).with_checker(checker())
}

fn picture(side: u32, seed: u8) -> RgbaImage {
    RgbaImage::from_fn(side, side, |x, y| {
        Rgba([(x * 255 / side) as u8, (y * 255 / side) as u8, seed, 255])
    })
}

fn still(side: u32, format: ImageFormat) -> Bytes {
    let mut out = Cursor::new(Vec::new());
    picture(side, 7).write_to(&mut out, format).unwrap();
    out.into_inner().into()
}

fn animation(side: u32, frames: u8) -> Bytes {
    let mut out = Vec::new();
    let mut encoder = GifEncoder::new(&mut out);
    for seed in 0..frames {
        let delay = Delay::from_numer_denom_ms(100, 1);
        let frame = Frame::from_parts(picture(side, seed * 20), 0, 0, delay);
        encoder.encode_frame(frame).unwrap();
    }
    drop(encoder);
    out.into()
}

#[tokio::test]
async fn it_answers_as_a_check_in_the_api_does() {
    let limits = Limits::emote();
    for file in [
        still(300, ImageFormat::Png),
        still(300, ImageFormat::WebP),
        animation(64, 5),
    ] {
        let here = cyex_tv_media::probe(&file, &limits).unwrap();
        let there = gate().probe(file, limits).await.unwrap().unwrap();
        assert_eq!(
            (there.format, there.width, there.height, there.frames),
            (here.format, here.width, here.height, here.frames)
        );
        assert_eq!(there.animated, here.animated);
        assert_eq!(there.frame_hashes, here.frame_hashes);
        assert_eq!(there.pixel_hash, here.pixel_hash);
    }
    for file in [&b"<svg/>"[..], b"\x89PNG\r\n\x1a\nno", b""] {
        let here = cyex_tv_media::probe(file, &limits).unwrap_err();
        let there = gate().probe(Bytes::copy_from_slice(file), limits).await;
        assert_eq!(there.unwrap().unwrap_err(), here);
    }
}

#[tokio::test]
async fn it_checks_the_animated_sizes_too() {
    let file = animation(64, 5);
    let fits = gate()
        .animated_sizes(file, AvatarRules::limits(), Sizes::Avatar)
        .await;
    assert_eq!(fits.unwrap(), Ok(()));
}

#[tokio::test]
async fn a_picture_that_needs_more_memory_than_it_may_have_is_refused() {
    let file = still(1000, ImageFormat::Png);
    let small =
        CheckGate::new(1, Duration::from_secs(20)).with_checker(checker().with_memory(16 << 20));
    let refused = small.probe(file.clone(), Limits::emote()).await;
    // What gives up first, the decoder or the process, decides the words.
    assert!(
        matches!(
            refused,
            Ok(Err(MediaError::TooLarge(_) | MediaError::Invalid(_)))
        ),
        "{refused:?}"
    );
    // With room enough it is fine.
    assert!(gate().probe(file, Limits::emote()).await.unwrap().is_ok());
}

#[tokio::test]
async fn without_its_program_the_fault_is_ours() {
    let gate = CheckGate::new(1, Duration::from_secs(1))
        .with_checker(Checker::new(PathBuf::from("/not/there")));
    let err = gate
        .probe(still(8, ImageFormat::Png), Limits::emote())
        .await
        .unwrap_err();
    assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_check_says_how_much_of_the_file_wall_is_up() {
    let reader = Reader::new(program(), COMMAND, []);
    // How much depends on the kernel; that it is told doesn't.
    reader.wall().await.unwrap();
    assert!(reader.try_out().await);
    let gone = Reader::new(PathBuf::from("/not/there"), COMMAND, []);
    assert!(!gone.try_out().await);
}
