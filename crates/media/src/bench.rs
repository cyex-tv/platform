//! How long a badge takes to check and to make, on pictures generated here (no fixtures in the
//! repo). Ignored by default; run in release:
//!
//! `cargo test -p cyex-tv-media --release bench -- --ignored --nocapture`

use std::time::Instant;

use crate::encode::{self, Profile};
use crate::{Limits, decode_frames};

/// A 6×6×6 colour cube: every colour a GIF frame here can use.
fn palette() -> Vec<u8> {
    let mut out = Vec::with_capacity(216 * 3);
    for r in 0..6u8 {
        for g in 0..6u8 {
            for b in 0..6u8 {
                out.extend([r * 51, g * 51, b * 51]);
            }
        }
    }
    out
}

/// A cheap, fixed hash of a pixel and frame, for noise that is the same on every run.
fn hash(x: u32, y: u32, i: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x9E37_79B9) ^ y.wrapping_mul(0x85EB_CA6B) ^ i.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

/// An animated GIF of moving gradients with dithering noise of `noise` levels (of 255) on top:
/// not trivially compressible, as busy badge art isn't.
pub(crate) fn busy_gif(side: u32, frames: u32, delay_ms: u16, noise: i32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let side16 = u16::try_from(side).unwrap();
        let mut enc = gif::Encoder::new(&mut out, side16, side16, &palette()).unwrap();
        enc.set_repeat(gif::Repeat::Infinite).unwrap();
        let level = |v: i32| (v.clamp(0, 255) * 5 + 127) / 255;
        for i in 0..frames {
            let mut buffer = Vec::with_capacity((side * side) as usize);
            for y in 0..side {
                for x in 0..side {
                    let n = |k: u32| {
                        if noise == 0 {
                            0
                        } else {
                            (hash(x, y, i * 3 + k) % (2 * noise as u32 + 1)) as i32 - noise
                        }
                    };
                    let r = ((x * 255 / side + i * 3) % 256) as i32;
                    let g = ((y * 255 / side + i * 2) % 256) as i32;
                    let b = (((x + y) * 128 / side + i * 5) % 256) as i32;
                    let idx = level(r + n(0)) * 36 + level(g + n(1)) * 6 + level(b + n(2));
                    buffer.push(u8::try_from(idx).unwrap());
                }
            }
            let frame = gif::Frame {
                width: side16,
                height: side16,
                buffer: buffer.into(),
                delay: delay_ms / 10,
                ..gif::Frame::default()
            };
            enc.write_frame(&frame).unwrap();
        }
    }
    out
}

/// FNV-1a, to tell whether two runs made the same bytes.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

fn ms(t: Instant) -> u128 {
    t.elapsed().as_millis()
}

fn run(label: &str, bytes: &[u8]) {
    let limits = Limits {
        // Generated noise doesn't compress as an upload would; the size cap isn't measured here.
        max_bytes: usize::MAX,
        ..Limits::builtin_badge()
    };
    let profile = Profile::BADGE;
    println!("== {label}: {} KB", bytes.len() / 1024);

    let t = Instant::now();
    let (_, frames) = decode_frames(bytes, &limits, &mut |_, _, _| Ok(())).unwrap();
    println!("decode only ({frames} frames): {} ms", ms(t));

    let t = Instant::now();
    let check = encode::check_animated_scales(bytes, &limits, &profile);
    println!(
        "upload check: {} ms ({:?})",
        ms(t),
        check.as_ref().map_err(|e| e.to_string())
    );

    let t = Instant::now();
    match encode::transcode_with(bytes, &limits, &profile) {
        Ok(enc) => {
            println!("transcode: {} ms", ms(t));
            for v in enc.webp.iter().chain(&enc.avif) {
                println!(
                    "  {:20} {:>8} B  {:016x}",
                    v.name,
                    v.bytes.len(),
                    fnv(&v.bytes)
                );
            }
        }
        Err(err) => println!("transcode: {} ms, refused: {err}", ms(t)),
    }
}

#[test]
#[ignore = "a timing run, not a check: run it in release with --ignored --nocapture"]
fn bench_badge_processing() {
    let noise: i32 = std::env::var("BENCH_NOISE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24);
    let only = std::env::var("BENCH_ONLY").unwrap_or_default();
    if only.is_empty() || only == "typical" {
        run(
            "typical 128 px, 60 frames at 40 ms",
            &busy_gif(128, 60, 40, noise),
        );
    }
    if only.is_empty() || only == "worst" {
        run(
            "worst 512 px, 500 frames at 20 ms",
            &busy_gif(512, 500, 20, noise),
        );
    }
    if only == "custom" {
        let n = |k: &str, d: u32| {
            std::env::var(k)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        let (side, frames, delay) = (
            n("BENCH_SIDE", 256),
            n("BENCH_FRAMES", 100),
            n("BENCH_DELAY", 20),
        );
        run(
            &format!("custom {side} px, {frames} frames at {delay} ms"),
            &busy_gif(side, frames, u16::try_from(delay).unwrap(), noise),
        );
    }
}
