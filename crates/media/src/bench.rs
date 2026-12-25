//! How long a picture takes to read, check and make, on pictures generated here (no fixtures in
//! the repo). Ignored by default; run in release:
//!
//! `cargo test -p cyex-tv-media --release bench -- --ignored --nocapture`

use std::path::PathBuf;
use std::time::Instant;

use image::RgbaImage;
use webp_animation::prelude::{EncoderOptions, EncodingConfig, EncodingType};

use crate::avis::{AvisEncoder, tiles_for};
use crate::encode::{self, Profile};
use crate::{Limits, decode_frames, probe};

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

fn run(label: &str, bytes: &[u8], limits: Limits, profile: &Profile) {
    let limits = Limits {
        // Generated noise doesn't compress as an upload would; the size cap isn't measured here.
        max_bytes: usize::MAX,
        ..limits
    };
    println!("== {label}: {} KB", bytes.len() / 1024);

    let t = Instant::now();
    match decode_frames(bytes, &limits, &mut |_, _, _| Ok(())) {
        Ok((_, frames)) => println!("decode only ({frames} frames): {} ms", ms(t)),
        Err(err) => return println!("decode refused: {err}"),
    }

    // What the API does with an upload before it answers: every pixel read, then the size check.
    let t = Instant::now();
    probe(bytes, &limits).unwrap();
    println!("probe: {} ms", ms(t));

    let t = Instant::now();
    let check = encode::check_animated_scales(bytes, &limits, profile);
    println!(
        "size check: {} ms ({:?})",
        ms(t),
        check.as_ref().map_err(|e| e.to_string())
    );

    let t = Instant::now();
    match encode::transcode_with(bytes, &limits, profile) {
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
    let badge = |label: &str, bytes: &[u8]| {
        run(label, bytes, Limits::builtin_badge(), &Profile::BADGE);
    };
    if only.is_empty() || only == "typical" {
        badge(
            "typical 128 px, 60 frames at 40 ms",
            &busy_gif(128, 60, 40, noise),
        );
    }
    if only.is_empty() || only == "worst" {
        badge(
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
        badge(
            &format!("custom {side} px, {frames} frames at {delay} ms"),
            &busy_gif(side, frames, u16::try_from(delay).unwrap(), noise),
        );
    }
}

/// One frame of moving gradients with `noise` levels of grain, soft at the left edge.
fn picture(width: u32, height: u32, i: u32, noise: i32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let n = if noise == 0 {
            0
        } else {
            (hash(x, y, i) % (2 * noise as u32 + 1)) as i32 - noise
        };
        let c = |v: u32| ((v % 256) as i32 + n).clamp(0, 255) as u8;
        let alpha = (x * 2048 / width).min(255) as u8;
        image::Rgba([
            c(x * 255 / width + i * 3),
            c(y * 255 / height + i * 2),
            c((x + y) * 128 / height + i * 5),
            alpha,
        ])
    })
}

/// The frames as the WebP an uploader would otherwise send: lossy, quality 90.
fn webp_of(width: u32, height: u32, frames: u32, delay: u32, noise: i32) -> Vec<u8> {
    let options = EncoderOptions {
        encoding_config: Some(EncodingConfig {
            quality: 90.0,
            method: 4,
            encoding_type: EncodingType::Lossy(Default::default()),
        }),
        ..EncoderOptions::default()
    };
    let mut enc = webp_animation::Encoder::new_with_options((width, height), options).unwrap();
    for i in 0..frames {
        let at = i32::try_from(i * delay).unwrap();
        enc.add_frame(picture(width, height, i, noise).as_raw(), at)
            .unwrap();
    }
    let end = i32::try_from(frames * delay).unwrap();
    enc.finalize(end).unwrap().to_vec()
}

/// The same frames as AVIF: `ravif` for one, the worker's own `avis` writer for an animation.
fn avif_of(width: u32, height: u32, frames: u32, delay: u32, noise: i32) -> Vec<u8> {
    if frames == 1 {
        let image = picture(width, height, 0, noise);
        let pixels: Vec<ravif::RGBA8> = image
            .pixels()
            .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
            .collect();
        let pixels = ravif::Img::new(&pixels[..], width as usize, height as usize);
        return ravif::Encoder::new()
            .with_quality(80.0)
            .with_speed(8)
            .encode_rgba(pixels)
            .unwrap()
            .avif_file;
    }
    let tiles = tiles_for(width, height);
    let mut enc = AvisEncoder::new_tiled(width, height, 80.0, 10, tiles, tiles).unwrap();
    for i in 0..frames {
        enc.add_frame(&picture(width, height, i, noise), delay)
            .unwrap();
    }
    enc.finish(None).unwrap().bytes
}

/// The file from `BENCH_CACHE`, or made and kept there: the big AVIFs take minutes to encode.
fn cached(name: &str, make: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    let Some(dir) = std::env::var_os("BENCH_CACHE").map(PathBuf::from) else {
        return make();
    };
    let path = dir.join(name);
    if let Ok(bytes) = std::fs::read(&path) {
        return bytes;
    }
    let bytes = make();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(path, &bytes).unwrap();
    bytes
}

/// Reading AVIF against reading WebP of the same content, under the paint rules. `BENCH_ONLY`
/// picks one case by name; `BENCH_NOISE` (default 4) sets the grain, and so the file size.
#[test]
#[ignore = "a timing run, not a check: run it in release with --ignored --nocapture"]
fn bench_avif_reading() {
    let noise: i32 = std::env::var("BENCH_NOISE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);
    let only = std::env::var("BENCH_ONLY").unwrap_or_default();
    // Name, width, height, frames, delay (ms). The last two are 131 MP, the paint limit.
    let cases: [(&str, u32, u32, u32, u32); 5] = [
        ("animation", 512, 512, 120, 40),
        ("still-paint", 4096, 512, 1, 0),
        ("animated-paint", 4096, 512, 24, 40),
        ("worst-square", 512, 512, 500, 20),
        ("worst-wide", 4096, 512, 62, 40),
    ];
    for (name, w, h, frames, delay) in cases {
        if !only.is_empty() && only != name {
            continue;
        }
        let avif = cached(&format!("{name}-{noise}.avif"), || {
            avif_of(w, h, frames, delay, noise)
        });
        let webp = cached(&format!("{name}-{noise}.webp"), || {
            webp_of(w, h, frames, delay, noise)
        });
        for (format, bytes) in [("AVIF", &avif), ("WebP", &webp)] {
            run(
                &format!("{name} {w}x{h}, {frames} frames, {format}"),
                bytes,
                Limits::builtin_paint(),
                &Profile::PAINT,
            );
        }
    }
}

/// Animated AVIF against the paint's own WebP, for the paint in `BENCH_FILE`: `BENCH_FRAMES`
/// (default 24) frames at each size from 2x up, at the qualities and speeds listed, on one thread.
#[test]
#[ignore = "a timing run, not a check: run it in release with --ignored --nocapture"]
fn bench_paint_avis() {
    let bytes = std::fs::read(std::env::var("BENCH_FILE").unwrap()).unwrap();
    let keep: usize = std::env::var("BENCH_FRAMES").map_or(24, |n| n.parse().unwrap());
    let mut frames: Vec<(RgbaImage, u32)> = Vec::new();
    let mut total = 0;
    decode_frames(&bytes, &Limits::builtin_paint(), &mut |_, frame, delay| {
        total += 1;
        if frames.len() < keep {
            frames.push((frame, delay));
        }
        Ok(())
    })
    .unwrap();
    let (w, h) = frames[0].0.dimensions();
    println!(
        "{w}x{h}, {total} frames, {} bytes, first {keep} used",
        bytes.len()
    );
    std::thread::scope(|scope| {
        for step in Profile::PAINT.steps(w, h).into_iter().skip(1) {
            let small: Vec<(RgbaImage, u32)> = frames
                .iter()
                .map(|(f, d)| (encode::Source::new(f).resize(step.size), *d))
                .collect();
            let mut enc = webp_animation::Encoder::new_with_options(
                step.size,
                EncoderOptions {
                    encoding_config: Some(EncodingConfig {
                        quality: 90.0,
                        method: 4,
                        encoding_type: EncodingType::Lossy(Default::default()),
                    }),
                    ..EncoderOptions::default()
                },
            )
            .unwrap();
            let mut at = 0;
            for (f, d) in &small {
                enc.add_frame(f.as_raw(), at).unwrap();
                at += i32::try_from(*d).unwrap();
            }
            let webp = enc.finalize(at).unwrap().to_vec();
            let small = std::sync::Arc::new((small, webp));
            for (quality, speed) in [
                (96.0, 9),
                (90.0, 9),
                (85.0, 9),
                (80.0, 9),
                (80.0, 10),
                (70.0, 10),
            ] {
                let (small, step) = (small.clone(), step.clone());
                scope.spawn(move || {
                    let (frames, webp) = &*small;
                    let start = Instant::now();
                    let tiles = tiles_for(step.size.0, step.size.1);
                    let mut enc =
                        AvisEncoder::new_tiled(step.size.0, step.size.1, quality, speed, tiles, 1)
                            .unwrap();
                    for (f, d) in frames {
                        enc.add_frame(f, *d).unwrap();
                    }
                    let done = enc.finish(Some(webp)).unwrap();
                    let secs = start.elapsed().as_secs_f64();
                    let mp = f64::from(step.size.0 * step.size.1) * frames.len() as f64 / 1e6;
                    println!(
                        "{:>3} {}x{} q{quality} s{speed}: avif {} KB {:.1} dB, webp {} KB {:.1} dB, {:.0} %, {secs:.1} s, {:.1} s per MP",
                        step.stem, step.size.0, step.size.1,
                        done.bytes.len() / 1024, done.psnr,
                        webp.len() / 1024, done.webp_psnr.unwrap(),
                        done.bytes.len() as f64 * 100.0 / webp.len() as f64, secs / mp
                    );
                });
            }
        }
    });
}
