//! Animated AVIF at a paint's 2x and 4x sizes (ADR 0096), made after the paint's other files.
//!
//! These take minutes, so they aren't part of [`crate::encode`]'s pass: the worker makes them in a
//! lane of their own while the paint is already in use. One size after another would decode the
//! upload again for each, so both are fed from one decode, on the caller's thread.

use std::sync::atomic::{AtomicBool, Ordering};

use image::RgbaImage;

use crate::avis::{AvisEncoder, tiles_for};
use crate::encode::{Kind, Profile, SMALL_FRAME_MS, Source, Step, Variant};
use crate::{Limits, MediaError, decode_frames};

/// The sizes made here. 1x comes with the paint's other files; `512` is used too rarely.
pub const STEMS: [&str; 2] = ["2x", "4x"];
/// Quality 90 at speed 9: on a real paint about a sixth to an eighth of the WebP's bytes at
/// nearly its closeness to the source (4x: 42.7 dB against 43.8). The 96 of the other animated
/// AVIFs is closer than the WebP, and twice as large.
const QUALITY: f32 = 90.0;
const SPEED: u8 = 9;

/// One size being made.
struct Lane {
    step: Step,
    encoder: AvisEncoder,
    /// The last kept frame and when it starts (ms), until the next one says how long it shows.
    held: Option<(RgbaImage, u32)>,
    slot: Option<u32>,
}

impl Lane {
    fn frame(&mut self, source: &Source<'_>, start: u32) -> Result<(), MediaError> {
        if self.step.light {
            // The frames the WebP at this size keeps.
            let slot = start / SMALL_FRAME_MS;
            if self.slot.replace(slot) == Some(slot) {
                return Ok(());
            }
        }
        self.end(start)?;
        self.held = Some((source.resize(self.step.size), start));
        Ok(())
    }

    /// The held frame shows until `at`.
    fn end(&mut self, at: u32) -> Result<(), MediaError> {
        match self.held.take() {
            Some((frame, from)) => self
                .encoder
                .add_frame(&frame, at.saturating_sub(from).max(1)),
            None => Ok(()),
        }
    }
}

/// Decodes an animated paint under `limits` and makes the sizes named in `stems` (of [`STEMS`]) as
/// animated AVIF. Stops with [`MediaError::Cancelled`] at the next frame once `cancel` is set. A
/// still picture gives none.
pub fn make(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    stems: &[&str],
    cancel: &AtomicBool,
) -> Result<Vec<Variant>, MediaError> {
    let mut lanes: Vec<Lane> = Vec::new();
    // A picture smaller than 4x has the same file at both sizes: made once.
    let mut same: Vec<(Step, usize)> = Vec::new();
    let mut start = 0u32;
    let mut frames = 0u32;
    decode_frames(bytes, limits, &mut |_, frame, delay| {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        if frames == 0 {
            let (w, h) = frame.dimensions();
            for step in profile.steps(w, h) {
                if !stems.contains(&step.stem.as_str()) {
                    continue;
                }
                if let Some(i) = lanes.iter().position(|l| l.step.size == step.size) {
                    same.push((step, i));
                    continue;
                }
                let (w, h) = step.size;
                lanes.push(Lane {
                    encoder: AvisEncoder::new_tiled(w, h, QUALITY, SPEED, tiles_for(w, h), 1)?
                        .without_webp_check(),
                    step,
                    held: None,
                    slot: None,
                });
            }
        }
        let source = Source::new(&frame);
        for lane in &mut lanes {
            lane.frame(&source, start)?;
        }
        start = start.saturating_add(delay);
        frames += 1;
        Ok(())
    })?;
    if frames < 2 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for mut lane in lanes {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        lane.end(start)?;
        out.push(variant(&lane.step, lane.encoder.finish(None)?.bytes));
    }
    for (step, i) in same {
        let bytes = out[i].bytes.clone();
        out.push(variant(&step, bytes));
    }
    Ok(out)
}

fn variant(step: &Step, bytes: Vec<u8>) -> Variant {
    Variant {
        name: format!("{}.avif", step.stem),
        kind: Kind::Avif,
        scale: step.scale,
        width: step.size.0,
        height: step.size.1,
        is_static: false,
        bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::busy_gif;

    fn never() -> AtomicBool {
        AtomicBool::new(false)
    }

    /// Frames, sides and total time of an animated AVIF, read back by our own reader.
    fn read(bytes: &[u8]) -> (u32, u32, u32, u32) {
        let (mut n, mut ms, mut sides) = (0, 0, (0, 0));
        decode_frames(bytes, &Limits::builtin_paint(), &mut |_, f, delay| {
            n += 1;
            ms += delay;
            sides = f.dimensions();
            Ok(())
        })
        .unwrap();
        (n, sides.0, sides.1, ms)
    }

    #[test]
    fn a_paint_gets_both_sizes_with_its_timing() {
        // 12 frames of 20 ms: 2x is light and keeps every other one, 4x keeps all.
        let gif = busy_gif(300, 12, 20, 10);
        let limits = Limits::builtin_paint();
        let made = make(&gif, &limits, &Profile::PAINT, &STEMS, &never()).unwrap();
        let names: Vec<_> = made.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["2x.avif", "4x.avif"]);
        assert_eq!(read(&made[0].bytes), (6, 128, 128, 240));
        assert_eq!(read(&made[1].bytes), (12, 256, 256, 240));
        assert!(made.iter().all(|v| !v.is_static && v.kind == Kind::Avif));
    }

    #[test]
    fn a_small_paint_has_one_file_under_both_names() {
        let gif = busy_gif(100, 4, 40, 10);
        let limits = Limits::builtin_paint();
        let made = make(&gif, &limits, &Profile::PAINT, &STEMS, &never()).unwrap();
        assert_eq!(made.len(), 2);
        assert_eq!((made[0].width, made[1].width), (100, 100));
        assert_eq!(made[0].bytes, made[1].bytes);
        let one = make(&gif, &limits, &Profile::PAINT, &["4x"], &never()).unwrap();
        assert_eq!((one.len(), one[0].name.as_str()), (1, "4x.avif"));
    }

    /// The whole job on the paint in `BENCH_FILE`; the files go to `BENCH_OUT`.
    #[test]
    #[ignore = "a timing run, not a check: run it in release with --ignored --nocapture"]
    fn bench_paint_avif_job() {
        let bytes = std::fs::read(std::env::var("BENCH_FILE").unwrap()).unwrap();
        let start = std::time::Instant::now();
        let limits = Limits::builtin_paint();
        for v in make(&bytes, &limits, &Profile::PAINT, &STEMS, &never()).unwrap() {
            println!(
                "{} {}x{} {} KB",
                v.name,
                v.width,
                v.height,
                v.bytes.len() / 1024
            );
            if let Ok(dir) = std::env::var("BENCH_OUT") {
                std::fs::write(std::path::Path::new(&dir).join(&v.name), &v.bytes).unwrap();
            }
        }
        println!("{:.0} s", start.elapsed().as_secs_f64());
    }

    #[test]
    fn a_still_gives_none_and_a_cancelled_one_stops() {
        let limits = Limits::builtin_paint();
        let still = busy_gif(64, 1, 40, 0);
        assert!(
            make(&still, &limits, &Profile::PAINT, &STEMS, &never())
                .unwrap()
                .is_empty()
        );
        let gif = busy_gif(64, 4, 40, 0);
        assert!(matches!(
            make(
                &gif,
                &limits,
                &Profile::PAINT,
                &STEMS,
                &AtomicBool::new(true)
            ),
            Err(MediaError::Cancelled)
        ));
    }
}
