//! Emote files from an original (ADR 0012): WebP at 1x to 4x (animated when the original is),
//! AVIF at 1x to 4x for still images (each only where it is smaller than the WebP at that size),
//! and static first frames (WebP, and AVIF on the same rule) for animated ones. An original at
//! least 256 px tall also gets `8x` (256 px) for the emote page and sharp screens. Still emote
//! files are lossless WebP, without an AVIF, where that is no larger than the lossy one (flat art).
//! An animated one also gets animated AVIF at each size where it beats the animated WebP (no
//! larger, at least as close to the source; ADR 0012, amended), within a work and time cap.
//!
//! The original is decoded frame by frame; each frame is resized to every scale and fed to that
//! scale's WebP encoder, so the full animation is never held in memory. Every scale is made on a
//! thread of its own, side by side, while the next frames are decoded (a few at most are held);
//! the files are the same as when the scales were made one after another.
//!
//! Badges follow the cyex badge size ladder ([`Profile::BADGE`]): 18, 36 and 72 px (`1x`, `2x`,
//! `4x`), then `128`, `256` and `512`, each scaled from one 512 px master of the frame, and
//! `original`: the picture as uploaded (at most 512 px), every frame kept, never scaled.
//!
//! Small sizes play lighter (ADR 0058): a badge or paint file at most 128 px tall keeps at most
//! one frame per 40 ms (25 fps), each kept frame starting exactly when it did in the upload, so
//! the speed and the loop length stay the same. A chat size over its cap is made again at 20 fps,
//! then at a lower quality, before the picture is refused. Larger sizes keep every frame.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, OnceLock};
use std::thread::ScopedJoinHandle;
use std::time::{Duration, Instant};

use image::RgbaImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use webp_animation::{Encoder, EncoderOptions, EncodingConfig, EncodingType, LossyEncodingConfig};

use crate::avis::AvisEncoder;
use crate::{Canvas, Limits, MediaError, decode_frames};

/// 1x is this many pixels tall.
pub const BASE_HEIGHT: u32 = 32;
pub const SCALES: [u32; 4] = [1, 2, 3, 4];
/// Wider than 4:1 is scaled to fit (an upload wider than that is refused: [`crate::EmoteRules`]).
pub const MAX_ASPECT: u32 = crate::EmoteRules::MAX_ASPECT;
/// The tallest emote file for chat: 4x, 128 px (owner, 2026/11/22: "emotes should be max 128px
/// tall"). 1x to 4x are at most this tall, whatever the original's size or shape; a smaller
/// original is never scaled up. Only `8x` ([`EMOTE_DETAIL`]) is taller.
pub const EMOTE_MAX_HEIGHT: u32 = 128;
const _: () = assert!(BASE_HEIGHT * SCALES[SCALES.len() - 1] == EMOTE_MAX_HEIGHT);

/// The emote page's size, and sharp screens' (owner, 2026/12/23): `8x`, 256 px tall, made only when
/// the original is at least that tall. An animated file over 2 MB isn't kept (its still frame is).
pub const EMOTE_DETAIL: Large = Large {
    px: 256,
    max_animated_bytes: 2 * 1024 * 1024,
};

/// A size past a profile's scales: a square of `px`, named `{px}.webp` (`128.webp`,
/// `256_static.avif` and so on).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Large {
    pub px: u32,
    /// An animated file at this size over this many bytes isn't kept (its still frame is).
    pub max_animated_bytes: usize,
}

/// The sizes one kind of picture is made at: emotes, chat badges or paint images (ADR 0015).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// 1x is this many pixels tall.
    pub base_height: u32,
    pub scales: &'static [u32],
    /// Wider than this many times the height is scaled to fit.
    pub max_aspect: u32,
    /// Sizes past the scales (badges: 128, 256 and 512 px).
    pub large: &'static [Large],
    /// One more size, named like a scale (`8x`), made only from an original at least as tall as
    /// it is: a smaller one simply doesn't have it.
    pub detail: Option<Large>,
    /// Every size is scaled down with no rim beside a hard edge ([`Bounds`]), and its still file is
    /// saved lossless where that is no larger than the lossy WebP (flat art).
    pub crisp: bool,
    /// Every size is scaled from one master this many px tall: a bigger original is scaled down
    /// to it, a smaller one up. `None`: each size from the original, never above it.
    pub master: Option<u32>,
    /// An animated file at one of the scales over this many bytes fails the picture (chat sizes
    /// must animate).
    pub max_animated_scale_bytes: Option<usize>,
    /// A file named `original` is made as well: the picture at its own size (a bigger one is
    /// fitted into this many px), cut from the original itself, not from the master, with its
    /// animated file kept up to the cap given here. `None`: no such file.
    pub original: Option<Large>,
    /// A picture that isn't square is cut to the largest centred square first, every frame the
    /// same (profile pictures, ADR 0051). `false`: the shape is kept.
    pub crop_square: bool,
    /// Sizes at most this many px tall play at a lower frame rate ([`SMALL_FRAME_MS`]) and are
    /// fitted to their cap rather than refused at once (ADR 0058). `None`: every frame, everywhere.
    pub light_up_to: Option<u32>,
}

/// The tallest size that plays lighter: 128 px (chat badges, grid tiles, paints on names).
pub const LIGHT_UP_TO: u32 = 128;
/// A light size keeps at most one frame per this many ms: 25 fps. 40 ms is a whole number of GIF
/// ticks (10 ms), so every browser shows the timing exactly.
pub const SMALL_FRAME_MS: u32 = 40;
/// The lowest rate a light size drops to so that it fits its cap: 20 fps.
pub const SMALL_FRAME_MS_FLOOR: u32 = 50;
/// The quality a light size falls back to, last, before the picture is refused.
const WEBP_QUALITY_FIT: f32 = 75.0;

/// The cyex badge size ladder past the chat sizes, with the animated caps: 1, 2 and 4 MB.
const BADGE_LARGE: [Large; 3] = [
    Large {
        px: 128,
        max_animated_bytes: 1024 * 1024,
    },
    Large {
        px: 256,
        max_animated_bytes: 2 * 1024 * 1024,
    },
    Large {
        px: 512,
        max_animated_bytes: 4 * 1024 * 1024,
    },
];

/// The paint size past 4x: 512 px tall, animated only within 4 MB (else its still frame stands in).
const PAINT_LARGE: [Large; 1] = [Large {
    px: 512,
    max_animated_bytes: 4 * 1024 * 1024,
}];

/// The badge original: a file at the uploaded size (at most 512 px), animated within 8 MB (the
/// most an upload can be, so an upload's frames are never dropped for its size).
const BADGE_ORIGINAL: Large = Large {
    px: 512,
    max_animated_bytes: 8 * 1024 * 1024,
};

/// The file name stem of a picture at its own size.
pub const ORIGINAL_STEM: &str = "original";

/// The largest profile picture, and its master: 256 px (ADR 0051).
pub const AVATAR_MASTER: u32 = 256;
/// An animated profile picture file is at most 2 MB at any size (checked at upload on the largest).
pub const AVATAR_MAX_ANIMATED_BYTES: usize = 2 * 1024 * 1024;

/// The badge master, and the largest badge size: 512 px.
pub const BADGE_MASTER: u32 = 512;
/// An animated chat-size badge file (18, 36 or 72 px) is at most 512 KB.
pub const BADGE_MAX_ANIMATED_CHAT_BYTES: usize = 512 * 1024;

impl Profile {
    /// Emotes (ADR 0012): 32 px tall at 1x, 1x to 4x (so at most [`EMOTE_MAX_HEIGHT`], 128 px,
    /// tall), up to 4:1, and `8x` ([`EMOTE_DETAIL`]) from an original that is large enough.
    pub const EMOTE: Self = Self {
        base_height: BASE_HEIGHT,
        scales: &SCALES,
        max_aspect: MAX_ASPECT,
        large: &[],
        detail: Some(EMOTE_DETAIL),
        crisp: true,
        master: None,
        max_animated_scale_bytes: None,
        original: None,
        crop_square: false,
        light_up_to: None,
    };
    /// Chat badges (ADR 0015), the cyex badge size ladder: square 18, 36 and 72 px (`1x`, `2x`,
    /// `4x`, as chat badges are), then 128, 256 and 512 px, all scaled from one 512 px master.
    /// Animated: 18, 36 and 72 always (each at most 512 KB), 128, 256 and 512 only within 1, 2
    /// and 4 MB. Then `original`, the upload at its own size (at most 512 px).
    pub const BADGE: Self = Self {
        base_height: 18,
        scales: &[1, 2, 4],
        max_aspect: 1,
        large: &BADGE_LARGE,
        detail: None,
        crisp: false,
        master: Some(BADGE_MASTER),
        max_animated_scale_bytes: Some(BADGE_MAX_ANIMATED_CHAT_BYTES),
        original: Some(BADGE_ORIGINAL),
        crop_square: false,
        light_up_to: Some(LIGHT_UP_TO),
    };
    /// Paint images (ADR 0015, 0026): 64 px tall at 1x, then 2x and 4x (128 and 256 px), then
    /// `512` (512 px tall), up to 8:1. Each size is scaled from the original, never above it.
    pub const PAINT: Self = Self {
        base_height: 64,
        scales: &[1, 2, 4],
        max_aspect: 8,
        large: &PAINT_LARGE,
        detail: None,
        crisp: false,
        master: None,
        max_animated_scale_bytes: None,
        original: None,
        crop_square: false,
        light_up_to: Some(LIGHT_UP_TO),
    };

    /// Profile pictures (ADR 0051): squares of 32, 64, 128 and 256 px (`1x`, `2x`, `4x`, `8x`),
    /// all from one 256 px master of the centred square, so every size is the size its name says.
    /// Every size animates, each animated file at most [`AVATAR_MAX_ANIMATED_BYTES`].
    pub const AVATAR: Self = Self {
        base_height: 32,
        scales: &[1, 2, 4, 8],
        max_aspect: 1,
        large: &[],
        detail: None,
        crisp: false,
        master: Some(AVATAR_MASTER),
        max_animated_scale_bytes: Some(AVATAR_MAX_ANIMATED_BYTES),
        original: None,
        crop_square: true,
        light_up_to: None,
    };

    /// The badge sizes as configured (`CYEX_TV_LIMIT_BADGE_*`, see [`crate::config`]); [`Self::BADGE`]
    /// holds the built-in numbers.
    pub fn badge() -> &'static Self {
        static P: std::sync::OnceLock<Profile> = std::sync::OnceLock::new();
        P.get_or_init(|| crate::config::MediaConfig::current().badge_profile())
    }

    /// The paint sizes as configured.
    pub fn paint() -> &'static Self {
        static P: std::sync::OnceLock<Profile> = std::sync::OnceLock::new();
        P.get_or_init(|| crate::config::MediaConfig::current().paint_profile())
    }

    /// The size at `scale`: `base_height × scale` tall, at most `max_aspect` times as wide,
    /// aspect kept, never larger than the original.
    pub fn size_for(&self, width: u32, height: u32, scale: u32) -> (u32, u32) {
        self.fit(width, height, self.base_height * scale, false)
    }

    /// `width`×`height` fitted in a box `box_height` tall and `max_aspect` times as wide, aspect
    /// kept; larger than the original only when `grow`.
    fn fit(&self, width: u32, height: u32, box_height: u32, grow: bool) -> (u32, u32) {
        let box_h = f64::from(box_height);
        let box_w = box_h * f64::from(self.max_aspect);
        let mut factor = (box_h / f64::from(height)).min(box_w / f64::from(width));
        if !grow {
            factor = factor.min(1.0);
        }
        let w = (f64::from(width) * factor).round().max(1.0);
        let h = (f64::from(height) * factor).round().max(1.0);
        // Both are at most the larger of the original side and the box, so they fit in u32.
        (w as u32, h as u32)
    }

    /// The master's size for an original of `width`×`height`, when the profile has one.
    pub fn master_size(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        self.master.map(|m| self.fit(width, height, m, true))
    }

    /// Every size this profile makes for an original of `width`×`height`, smallest first.
    pub fn steps(&self, width: u32, height: u32) -> Vec<Step> {
        // With a master, every size comes from it; without, from the original.
        let (w, h) = self.master_size(width, height).unwrap_or((width, height));
        let mut out: Vec<Step> = self
            .scales
            .iter()
            .map(|&scale| {
                let size = self.size_for(w, h, scale);
                Step {
                    stem: format!("{scale}x"),
                    scale,
                    size,
                    max_animated_bytes: self.max_animated_scale_bytes,
                    required: true,
                    from_original: false,
                    light: self.is_light(size),
                    crisp: self.crisp,
                }
            })
            .collect();
        for large in self.large {
            let size = self.fit(w, h, large.px, false);
            out.push(Step {
                stem: large.px.to_string(),
                scale: (large.px + self.base_height / 2) / self.base_height,
                size,
                max_animated_bytes: Some(large.max_animated_bytes),
                required: false,
                from_original: false,
                light: self.is_light(size),
                crisp: self.crisp,
            });
        }
        if let Some(detail) = self.detail.filter(|d| h >= d.px) {
            out.push(self.detail_step(detail, self.fit(w, h, detail.px, false)));
        }
        if let Some(original) = self.original {
            // The picture's own size, from the picture itself (`width`×`height`, not the master).
            out.push(Step {
                stem: ORIGINAL_STEM.to_owned(),
                scale: (width.max(height).min(original.px) + self.base_height / 2)
                    / self.base_height,
                size: self.fit(width, height, original.px, false),
                max_animated_bytes: Some(original.max_animated_bytes),
                required: false,
                from_original: true,
                // The upload itself: every frame, always.
                light: false,
                crisp: self.crisp,
            });
        }
        out
    }

    fn detail_step(&self, detail: Large, size: (u32, u32)) -> Step {
        let scale = detail.px / self.base_height;
        Step {
            stem: format!("{scale}x"),
            scale,
            size,
            max_animated_bytes: Some(detail.max_animated_bytes),
            required: false,
            from_original: false,
            light: self.is_light(size),
            crisp: self.crisp,
        }
    }

    /// Whether a file of `size` plays at the lighter frame rate.
    fn is_light(&self, (_, h): (u32, u32)) -> bool {
        self.light_up_to.is_some_and(|px| h <= px)
    }

    /// Every file name stem (`1x`, `128`, …) every picture of this profile has, smallest first
    /// (so not the `detail` size, which a small original goes without).
    pub fn stems(&self) -> Vec<String> {
        self.steps(1, 1).into_iter().map(|s| s.stem).collect()
    }

    /// Every file name `transcode_with` can produce for this profile.
    pub fn all_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let detail = self.detail.map(|d| self.detail_step(d, (1, 1)).stem);
        for stem in self.stems().into_iter().chain(detail) {
            for kind in [Kind::Webp, Kind::Avif] {
                for is_static in [false, true] {
                    names.push(name(&stem, kind, is_static));
                }
            }
        }
        names
    }

    /// Whether `names` (a picture's files) hold every size of this profile, as an animated or
    /// a still WebP. A picture made before a size was added lacks it.
    pub fn is_complete<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        let names: Vec<&str> = names.into_iter().collect();
        self.stems().iter().all(|stem| {
            names.contains(&name(stem, Kind::Webp, false).as_str())
                || names.contains(&name(stem, Kind::Webp, true).as_str())
        })
    }
}

/// One of the profiles, by name: what another process is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sizes {
    Emote,
    Avatar,
    Badge,
    Paint,
}

impl Sizes {
    /// Badges and paints as configured.
    pub fn profile(self) -> &'static Profile {
        match self {
            Self::Emote => &Profile::EMOTE,
            Self::Avatar => &Profile::AVATAR,
            Self::Badge => Profile::badge(),
            Self::Paint => Profile::paint(),
        }
    }
}

/// One size a profile makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// `1x`, `4x`, `128`: the file name before `_static` and the extension.
    pub stem: String,
    /// `1` to `4` for the scales; a larger size carries its px ÷ the 1x height, rounded (a 128 px
    /// badge: 7).
    pub scale: u32,
    pub size: (u32, u32),
    /// The cap on this size's animated WebP.
    pub max_animated_bytes: Option<usize>,
    /// Over the cap fails the picture (`true`), or only drops the animated file (`false`).
    pub required: bool,
    /// Cut from the picture itself, not from the master (the `original` file).
    pub from_original: bool,
    /// Plays at the lighter frame rate (see [`Profile::light_up_to`]).
    pub light: bool,
    /// See [`Profile::crisp`].
    pub crisp: bool,
}

pub use crate::MIN_DELAY_MS;

const WEBP_QUALITY: f32 = 90.0;
/// Still AVIF.
const AVIF_QUALITY: f32 = 80.0;
const AVIF_SPEED: u8 = 8;
/// Animated AVIF (ADR 0012, amended): quality 96 at rav1e speed 9 measured at least as close to
/// the source as the animated WebP (quality 90) on every test picture, mostly smaller. Each one
/// is checked against its WebP anyway ([`crate::avis::Finished::beats_webp`]).
pub const AVIF_ANIMATED_QUALITY: f32 = 96.0;
pub const AVIF_ANIMATED_SPEED: u8 = 9;
/// The most work animated AVIF may take for one picture: width × height × frames, summed over the
/// sizes that get one. Past it the largest size stops first (its WebP stands), so a long or large
/// animation stays well inside the worker's time limit per job (ADR 0012: about 10 s for flat
/// art and 30 s for noise, on one core).
pub const ANIMATED_AVIF_MAX_PIXELS: u64 = 8_000_000;
/// A backstop for a stalled machine, not a budget: once a pass has run this long (wall time, from
/// its first frame) no animated AVIF is kept, so the job still ends inside the worker's 120 s limit.
/// What is made must not depend on the machine, its cores or its load, so the work is capped by
/// [`ANIMATED_AVIF_MAX_PIXELS`] alone: that comes to about 30 s on one core for noise, well under
/// this, so no upload within the limits gets near it on a working machine.
pub const ANIMATED_AVIF_MAX_TIME: std::time::Duration = std::time::Duration::from_secs(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Webp,
    Avif,
}

impl Kind {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Avif => "avif",
        }
    }
}

/// One emote file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    /// `2x.webp`, `1x_static.avif` and so on (ADR 0003).
    pub name: String,
    pub kind: Kind,
    pub scale: u32,
    pub width: u32,
    pub height: u32,
    /// The first frame of an animated emote.
    pub is_static: bool,
    /// Sent apart from the rest to another process.
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// What `transcode` made.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Encoded {
    pub canvas: Canvas,
    pub frames: u32,
    pub animated: bool,
    /// Written first: once these are stored the emote is usable.
    pub webp: Vec<Variant>,
    pub avif: Vec<Variant>,
}

/// The size at `scale` for an emote (see [`Profile::size_for`]).
pub fn size_for(width: u32, height: u32, scale: u32) -> (u32, u32) {
    Profile::EMOTE.size_for(width, height, scale)
}

fn name(stem: &str, kind: Kind, is_static: bool) -> String {
    let suffix = if is_static { "_static" } else { "" };
    format!("{stem}{suffix}.{}", kind.extension())
}

/// Every file name `transcode` can produce, whatever the image: each scale as WebP, AVIF, and
/// the static WebP and AVIF forms of an animation. Takedown deletes all of them, so a transcode
/// that was still running leaves nothing behind.
pub fn all_names() -> Vec<String> {
    Profile::EMOTE.all_names()
}

fn encode_err(err: impl std::fmt::Debug) -> MediaError {
    MediaError::Encode(format!("{err:?}"))
}

/// A frame resized with its alpha kept: the colour is premultiplied by alpha before
/// the filter and divided back after it. Resizing straight RGBA mixes the colour of see-through
/// pixels (often black) into the edge, which drew dark, ragged outlines around soft edges
/// (2026/11/30). The filter also overshoots beside a hard edge, which draws a faint light or dark
/// rim along outlines: for emotes every value is held between the lowest and highest of the pixels
/// around it ([`Bounds`]), so flat colour stays flat right up to the edge (2026/12/23).
///
/// A frame that is resized to several sizes: it is premultiplied to f32 once, on the first
/// resize that needs it, and every size is filtered from that copy.
///
/// The sizes are made on threads of their own, so the copy is made by whichever comes first and
/// shared.
pub(crate) struct Source<'a> {
    frame: Cow<'a, RgbaImage>,
    pre: OnceLock<image::Rgba32FImage>,
}

impl<'a> Source<'a> {
    pub(crate) fn new(frame: &'a RgbaImage) -> Self {
        Self {
            frame: Cow::Borrowed(frame),
            pre: OnceLock::new(),
        }
    }

    /// A source that holds its frame.
    pub(crate) fn owned(frame: RgbaImage) -> Source<'static> {
        Source {
            frame: Cow::Owned(frame),
            pre: OnceLock::new(),
        }
    }

    /// The frame as it is.
    pub(crate) fn frame(&self) -> &RgbaImage {
        &self.frame
    }

    pub(crate) fn dimensions(&self) -> (u32, u32) {
        self.frame.dimensions()
    }

    /// Drops the premultiplied copy (16 bytes a pixel), for a source nothing will resize any more.
    /// A later `resize` would make it again.
    pub(crate) fn release(&mut self) {
        self.pre.take();
    }

    /// Whether the premultiplied copy is alive.
    pub(crate) fn holds_copy(&self) -> bool {
        self.pre.get().is_some()
    }

    pub(crate) fn resize(&self, size: (u32, u32)) -> RgbaImage {
        self.resized(size, false)
    }

    /// The frame at a step's size.
    fn at(&self, step: &Step) -> RgbaImage {
        self.resized(step.size, step.crisp)
    }

    pub(crate) fn resized(&self, (w, h): (u32, u32), crisp: bool) -> RgbaImage {
        if self.frame.dimensions() == (w, h) {
            return self.frame.clone().into_owned();
        }
        let pre = self.pre.get_or_init(|| premultiplied(&self.frame));
        let mut small = image::imageops::resize(pre, w, h, FilterType::Lanczos3);
        if crisp {
            Bounds::of(pre, w, h).hold(&mut small);
        }
        let mut out = RgbaImage::new(w, h);
        for (src, dst) in small.pixels().zip(out.pixels_mut()) {
            let a = src[3].clamp(0.0, 1.0);
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            if a <= 0.5 / 255.0 {
                dst.0 = [0, 0, 0, 0];
            } else {
                dst.0 = [
                    byte(src[0] / a),
                    byte(src[1] / a),
                    byte(src[2] / a),
                    byte(a),
                ];
            }
        }
        out
    }
}

/// The lowest and highest value of each channel around every pixel of a resized picture: over the
/// source pixels within one resized pixel of its centre.
struct Bounds {
    low: Vec<[f32; 4]>,
    high: Vec<[f32; 4]>,
}

impl Bounds {
    fn of(src: &image::Rgba32FImage, w: u32, h: u32) -> Self {
        let (sw, sh) = src.dimensions();
        let columns = windows(sw, w);
        let width = columns.len();
        // Along each row first, then down the columns of that: far fewer reads than whole squares.
        let mut row_low = Vec::with_capacity(width * sh as usize);
        let mut row_high = Vec::with_capacity(width * sh as usize);
        for row in src.as_raw().chunks_exact(sw as usize * 4) {
            for &(from, to) in &columns {
                let mut low = [f32::INFINITY; 4];
                let mut high = [f32::NEG_INFINITY; 4];
                for px in row[from * 4..to * 4].as_chunks::<4>().0 {
                    for c in 0..4 {
                        low[c] = low[c].min(px[c]);
                        high[c] = high[c].max(px[c]);
                    }
                }
                row_low.push(low);
                row_high.push(high);
            }
        }
        let rows = windows(sh, h);
        let mut out = Self {
            low: vec![[f32::INFINITY; 4]; width * rows.len()],
            high: vec![[f32::NEG_INFINITY; 4]; width * rows.len()],
        };
        for (y, &(from, to)) in rows.iter().enumerate() {
            let at = y * width..(y + 1) * width;
            let (low, high) = (&mut out.low[at.clone()], &mut out.high[at]);
            for sy in from..to {
                let line = sy * width..(sy + 1) * width;
                for (o, i) in low.iter_mut().zip(&row_low[line.clone()]) {
                    for c in 0..4 {
                        o[c] = o[c].min(i[c]);
                    }
                }
                for (o, i) in high.iter_mut().zip(&row_high[line]) {
                    for c in 0..4 {
                        o[c] = o[c].max(i[c]);
                    }
                }
            }
        }
        out
    }

    fn hold(&self, small: &mut image::Rgba32FImage) {
        for (px, (low, high)) in small.pixels_mut().zip(self.low.iter().zip(&self.high)) {
            for c in 0..4 {
                px[c] = px[c].max(low[c]).min(high[c]);
            }
        }
    }
}

/// For each of `to` resized pixels along a side `from` px long, the source pixels (start, end)
/// within one resized pixel of its centre (never fewer than the source pixels beside it).
fn windows(from: u32, to: u32) -> Vec<(usize, usize)> {
    let ratio = f64::from(from) / f64::from(to);
    let reach = ratio.max(1.0);
    (0..to)
        .map(|i| {
            let centre = (f64::from(i) + 0.5) * ratio;
            let start = (centre - reach).floor().max(0.0) as usize;
            let end = ((centre + reach).ceil() as usize).min(from as usize);
            (start, end.max(start + 1))
        })
        .collect()
}

fn premultiplied(frame: &RgbaImage) -> image::Rgba32FImage {
    let (sw, sh) = frame.dimensions();
    let mut pre = image::Rgba32FImage::new(sw, sh);
    for (src, dst) in frame.pixels().zip(pre.pixels_mut()) {
        let a = f32::from(src[3]) / 255.0;
        dst.0 = [
            f32::from(src[0]) / 255.0 * a,
            f32::from(src[1]) / 255.0 * a,
            f32::from(src[2]) / 255.0 * a,
            a,
        ];
    }
    pre
}

/// Lossy WebP for emote art: libwebp's "drawing" tuning (little noise shaping and deblocking,
/// which smear flat colour and hard outlines), sharp RGB to YUV (colour stays put at edges), and
/// the alpha plane lossless with the best predictor, so edges keep every level of alpha.
fn lossy_config() -> LossyEncodingConfig {
    LossyEncodingConfig {
        alpha_compression: true,
        alpha_filtering: 2,
        alpha_quality: 100,
        use_sharp_yuv: true,
        ..LossyEncodingConfig::new_from_drawing_preset()
    }
}

/// `lossless`: the `original` size, whose pixels stay exactly as uploaded when it isn't resized.
fn webp_encoder((w, h): (u32, u32), lossless: bool, quality: f32) -> Result<Encoder, MediaError> {
    Encoder::new_with_options(
        (w, h),
        EncoderOptions {
            encoding_config: Some(EncodingConfig {
                quality: if lossless { 100.0 } else { quality },
                method: 4,
                encoding_type: if lossless {
                    EncodingType::Lossless
                } else {
                    EncodingType::Lossy(lossy_config())
                },
            }),
            ..EncoderOptions::default()
        },
    )
    .map_err(encode_err)
}

/// A still WebP: one frame through the same encoder comes out without an `ANIM` chunk.
fn webp_still(frame: &RgbaImage, lossless: bool) -> Result<Vec<u8>, MediaError> {
    let mut encoder = webp_encoder(frame.dimensions(), lossless, WEBP_QUALITY)?;
    encoder.add_frame(frame.as_raw(), 0).map_err(encode_err)?;
    Ok(encoder.finalize(100).map_err(encode_err)?.to_vec())
}

/// Whether a still AVIF of `avif_len` bytes is worth keeping next to the still WebP of the same
/// size (`webp_len`): only when it is smaller. A browser that takes AVIF picks it over the WebP,
/// so an AVIF that is not smaller would only cost bytes. With no WebP to compare (none was made at
/// that size) the AVIF is kept.
pub fn avif_still_pays(avif_len: usize, webp_len: Option<usize>) -> bool {
    webp_len.is_none_or(|webp| avif_len < webp)
}

fn avif_still(frame: &RgbaImage) -> Result<Vec<u8>, MediaError> {
    let (w, h) = frame.dimensions();
    let pixels: Vec<ravif::RGBA8> = frame
        .pixels()
        .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
        .collect();
    let width = usize::try_from(w).map_err(encode_err)?;
    let height = usize::try_from(h).map_err(encode_err)?;
    let out = ravif::Encoder::new()
        .with_quality(AVIF_QUALITY)
        .with_alpha_quality(AVIF_QUALITY)
        .with_speed(AVIF_SPEED)
        .encode_rgba(ravif::Img::new(&pixels[..], width, height))
        .map_err(encode_err)?;
    Ok(out.avif_file)
}

/// How one pass makes the light sizes: their frame time and the quality of the chat sizes.
#[derive(Clone, Copy, Debug)]
struct Fit {
    frame_ms: u32,
    chat_quality: f32,
}

impl Fit {
    /// Whether a light size keeps the frame starting at `start` ms: the first of each frame-time
    /// slot is kept, and shows until the next kept one starts, so the timing stays the upload's.
    fn keeps(self, slot: &mut Option<i32>, start: i32) -> bool {
        let now = start / i32::try_from(self.frame_ms.max(1)).unwrap_or(i32::MAX);
        if *slot == Some(now) {
            return false;
        }
        *slot = Some(now);
        true
    }
}

/// The passes tried in order until every chat size fits its cap (ADR 0058).
const FITS: [Fit; 3] = [
    Fit {
        frame_ms: SMALL_FRAME_MS,
        chat_quality: WEBP_QUALITY,
    },
    Fit {
        frame_ms: SMALL_FRAME_MS_FLOOR,
        chat_quality: WEBP_QUALITY,
    },
    Fit {
        frame_ms: SMALL_FRAME_MS_FLOOR,
        chat_quality: WEBP_QUALITY_FIT,
    },
];

/// A chat size over its cap: its size in bytes, its height and the cap.
#[derive(Clone, Copy, Debug)]
struct Over {
    bytes: usize,
    px: u32,
    cap: usize,
}

/// What a pass found out about a later pass's chat sizes, from the copies it made of them.
#[derive(Clone, Copy, Debug)]
enum Later {
    /// Every chat size fits: that pass will get past its caps.
    Fits,
    /// The first chat size over its cap: that pass would fail the same way.
    Over(Over),
    /// A copy failed: only that pass itself can say what happens.
    Unknown,
}

/// Why one pass failed.
enum PassError {
    /// A chat size came out over its cap: the next pass may fit. `later` says how each later pass
    /// would do at the chat sizes (empty when the pass didn't make copies for them).
    ChatTooLarge {
        over: Over,
        later: Vec<Later>,
    },
    Other(MediaError),
}

impl From<MediaError> for PassError {
    fn from(err: MediaError) -> Self {
        Self::Other(err)
    }
}

/// Decodes `bytes` under `limits` and makes every emote file.
pub fn transcode(bytes: &[u8], limits: &Limits) -> Result<Encoded, MediaError> {
    transcode_with(bytes, limits, &Profile::EMOTE)
}

/// Decodes `bytes` under `limits` and makes every file at `profile`'s sizes.
pub fn transcode_with(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
) -> Result<Encoded, MediaError> {
    run(bytes, limits, profile, None, ANIMATED_AVIF_MAX_PIXELS)
}

/// [`transcode_with`] that stops with [`MediaError::Cancelled`] soon after `cancel` is set: it is
/// checked for every decoded frame and between output sizes.
pub fn transcode_cancellable(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    cancel: &AtomicBool,
) -> Result<Encoded, MediaError> {
    run(
        bytes,
        limits,
        profile,
        Some(cancel),
        ANIMATED_AVIF_MAX_PIXELS,
    )
}

/// Whether an animated picture's chat sizes fit their cap once converted
/// ([`Profile::max_animated_scale_bytes`]), without making the rest: what an upload checks
/// before it is accepted. Encodes only the largest scale (the others are smaller), straight from
/// the original. A still picture, or a profile without the cap, always fits.
pub fn check_animated_scales(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
) -> Result<(), MediaError> {
    fitted(bytes, limits, profile, true, None, 0).map(|_| ())
}

fn kb(bytes: usize) -> usize {
    bytes.div_ceil(1024)
}

/// [`transcode_with`] under another animated AVIF work budget (tests).
#[cfg(test)]
pub(crate) fn transcode_with_avif_budget(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    avif_max_pixels: u64,
) -> Result<Encoded, MediaError> {
    run(bytes, limits, profile, None, avif_max_pixels)
}

fn run(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    cancel: Option<&AtomicBool>,
    avif_max_pixels: u64,
) -> Result<Encoded, MediaError> {
    fitted(bytes, limits, profile, false, cancel, avif_max_pixels)?
        .ok_or_else(|| encode_err("no pass made the files"))
}

/// Makes the files at the first pass whose chat sizes fit their cap. `None`: the upload check
/// learnt that a pass fits without making it (its files aren't wanted).
fn fitted(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    check_only: bool,
    cancel: Option<&AtomicBool>,
    avif_max_pixels: u64,
) -> Result<Option<Encoded>, MediaError> {
    let fits = if profile.light_up_to.is_some() {
        &FITS[..]
    } else {
        &FITS[..1]
    };
    let mut over = None;
    // What an earlier pass learnt about later ones: a pass whose chat sizes are known to be over
    // their cap is not made at all, as it would end the same way.
    let mut known: Vec<Option<Later>> = vec![None; fits.len()];
    for (i, &fit) in fits.iter().enumerate() {
        match known[i] {
            Some(Later::Over(o)) => {
                over = Some(o);
                continue;
            }
            // The check wants only the answer, and it is known.
            Some(Later::Fits) if check_only => return Ok(None),
            _ => {}
        }
        // A pass also makes its chat sizes as the later passes would (they are small), so a
        // picture over its cap is decoded and made in full only once more, at the pass that fits.
        // The upload check makes only the one size and usually fits at once: it looks ahead only
        // once the first pass is over.
        let ahead = match (check_only, i) {
            (false, 0) | (true, 1) if look_ahead() => &fits[i + 1..],
            _ => &[][..],
        };
        match pass(
            bytes,
            limits,
            profile,
            check_only,
            cancel,
            avif_max_pixels,
            fit,
            ahead,
        ) {
            Ok(encoded) => return Ok(Some(encoded)),
            Err(PassError::Other(err)) => return Err(err),
            Err(PassError::ChatTooLarge { over: o, later }) => {
                over = Some(o);
                for (k, l) in later.into_iter().enumerate() {
                    known[i + 1 + k] = Some(l);
                }
            }
        }
    }
    let Over { bytes, px, cap } = over.unwrap_or(Over {
        bytes: 0,
        px: 0,
        cap: 0,
    });
    Err(MediaError::TooLarge(if fits.len() > 1 {
        format!(
            "The animation is {} KB at {} px once converted, even at 20 fps and a lower quality, over the {} KB a chat size can be. Use fewer colors or a simpler picture.",
            kb(bytes),
            px,
            kb(cap)
        )
    } else {
        format!(
            "The animation is {} KB at {} px once converted, over the {} KB a chat size can be. Use fewer frames, fewer colors or a simpler picture.",
            kb(bytes),
            px,
            kb(cap)
        )
    }))
}

/// Whether a pass also makes the chat sizes as later passes would (always; tests switch it off
/// to compare with the passes made one by one).
fn look_ahead() -> bool {
    #[cfg(test)]
    {
        hooks::LOOK_AHEAD.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Switches for tests, per test thread (a pass coordinates on the caller's thread).
#[cfg(test)]
pub(crate) mod hooks {
    use std::cell::Cell;

    thread_local! {
        /// Passes made on this thread.
        pub(crate) static PASSES: Cell<u32> = const { Cell::new(0) };
        /// Whether the first pass looks ahead at the later ones.
        pub(crate) static LOOK_AHEAD: Cell<bool> = const { Cell::new(true) };
        /// Make this size's (by index) WebP fail at this frame (from 0).
        pub(crate) static FAIL_AT: Cell<Option<(usize, u32)>> = const { Cell::new(None) };
        /// Set the cancel flag once this frame (from 0) is decoded.
        pub(crate) static CANCEL_AT: Cell<Option<u32>> = const { Cell::new(None) };
        /// Passes on this thread act as if the machine had this many cores.
        pub(crate) static CORES: Cell<Option<usize>> = const { Cell::new(None) };
    }
}

/// One decoded frame as every size reads it: the frame as uploaded, the master scaled from it, or
/// both (the master for the scaled sizes, the upload for `original`). Each is premultiplied once
/// and filtered to every size from that. A frame no size reads isn't kept.
enum FrameSet {
    Upload(Source<'static>),
    Master(Source<'static>),
    Both {
        uploaded: Source<'static>,
        mastered: Source<'static>,
    },
}

impl FrameSet {
    /// What `step` is cut from: the upload for `original`, else the master (or the upload).
    fn source_for(&self, step: &Step) -> &Source<'static> {
        match self {
            Self::Upload(u) => u,
            Self::Master(m) => m,
            Self::Both { uploaded, .. } if step.from_original => uploaded,
            Self::Both { mastered, .. } => mastered,
        }
    }

    /// About how many bytes this frame holds: four a pixel, and sixteen more for a premultiplied
    /// copy, which a source has (or will have) when a size read from it is scaled.
    fn bytes(&self, steps: &[Step]) -> usize {
        let of = |s: &Source<'static>| {
            let (w, h) = s.dimensions();
            let px = w as usize * h as usize;
            let scaled = s.holds_copy()
                || steps
                    .iter()
                    .any(|st| std::ptr::eq(self.source_for(st), s) && st.size != (w, h));
            px * if scaled { 20 } else { 4 }
        };
        match self {
            Self::Upload(s) | Self::Master(s) => of(s),
            Self::Both { uploaded, mastered } => of(uploaded) + of(mastered),
        }
    }
}

/// The most decoded frames held at once, in bytes: the pass decodes ahead of the slowest size by
/// as many frames as fit.
const FRAMES_IN_FLIGHT_BYTES: usize = 64 * 1024 * 1024;
/// And the most by number: every size's queue has room for all of them from the start, and of a
/// picture of a few pixels millions would fit.
const FRAMES_IN_FLIGHT: usize = 256;

/// How many frames of `each` bytes are in flight at once, at least one.
pub(crate) fn frames_in_flight(each: usize) -> u32 {
    let fit = FRAMES_IN_FLIGHT_BYTES / each.max(1);
    u32::try_from(fit.clamp(1, FRAMES_IN_FLIGHT)).unwrap_or(1)
}

/// Says how many threads to work with, for a process that can't read what its container has.
/// rayon's own variable: it sizes the pool of the still AVIF encoder too, and with it how that
/// file is cut into tiles.
pub const THREADS: &str = "RAYON_NUM_THREADS";

/// The threads this machine runs at once (one if it can't tell), unless [`THREADS`] says.
fn cores() -> usize {
    #[cfg(test)]
    if let Some(n) = hooks::CORES.with(std::cell::Cell::get) {
        return n;
    }
    std::env::var(THREADS)
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get))
}

/// What the pass sends the thread making one size.
enum Job {
    /// The next decoded frame, starting at `start` ms. `avis_late`: the pass ran past
    /// [`ANIMATED_AVIF_MAX_TIME`].
    Frame {
        set: Arc<FrameSet>,
        start: i32,
        avis_late: bool,
    },
    /// The animated AVIF at this size stops (the work budget); its WebP stands.
    DropAvis,
    /// Every frame is in and the loop ends at `end` ms: finish the WebP.
    Finish { end: i32 },
    /// Finish the animated AVIF too (`true`), or leave it.
    FinishAvis(bool),
}

/// What a size's thread answers to a frame.
struct FrameDone {
    /// Which frame (from 0) this answers.
    frame: u32,
    failure: Option<MediaError>,
    avis_dropped: bool,
}

/// What a size's thread answers to [`Job::Finish`]: its animated WebP's length, and the lengths of
/// the copies made for later passes.
struct WebpDone {
    webp: Result<usize, MediaError>,
    ahead: Vec<Result<usize, MediaError>>,
}

/// What a size's thread made.
struct Made {
    webp: Vec<u8>,
    /// The finished animated AVIF: `None` when it wasn't finished, `Some(None)` if it failed.
    avis: Option<Option<crate::avis::Finished>>,
}

/// A size's thread reports to the pass with these, tagged by its index.
enum Report {
    /// The thread's encoders are made (or failed to be): sent once, before any frame.
    Ready(Result<(), MediaError>),
    Frame(FrameDone),
    Finish(WebpDone),
}

/// One size, made on its own thread (libwebp's encoder stays on the thread that made it).
struct Scale {
    step: Step,
    /// Taken when the WebP is finished.
    encoder: Option<Encoder>,
    /// The animated AVIF at this size, made once a second frame is kept.
    avis: Option<AvisEncoder>,
    /// The tiles its animated AVIF is cut into (by its size alone) and the threads that encode
    /// them (by the machine).
    tiles: Tiles,
    /// The last kept frame at this size and when it starts (ms), held until the next kept frame
    /// (or the end) says how long it shows.
    held: Option<(RgbaImage, i32)>,
    /// Stopped for the work budget, or failed: no animated AVIF at this size.
    avis_dropped: bool,
    /// The frame-time slot of the last frame kept, for a light size.
    slot: Option<i32>,
    /// Copies of this chat size as later passes would make it.
    ahead: Vec<Ahead>,
}

/// A chat size as a later pass would make it.
struct Ahead {
    fit: Fit,
    encoder: Encoder,
    slot: Option<i32>,
    /// A frame didn't go in: what that pass makes is left to it.
    failed: bool,
}

/// How a size's thread is set up.
struct Lane<'a> {
    index: usize,
    step: Step,
    fit: Fit,
    ahead: Vec<Fit>,
    avis_on: bool,
    tiles: Tiles,
    cancel: Option<&'a AtomicBool>,
    /// A frame (from 0) whose WebP is made to fail (tests).
    #[cfg(test)]
    fail_at: Option<u32>,
}

/// The thread making one size: frames in, files out.
fn lane(lane: Lane<'_>, jobs: &Receiver<Job>, reports: &Sender<(usize, Report)>) -> Option<Made> {
    let Lane {
        index,
        step,
        fit,
        ahead,
        avis_on,
        tiles,
        cancel,
        #[cfg(test)]
        fail_at,
    } = lane;
    let report = |r: Report| {
        // The pass stopped listening only when it is ending anyway.
        let _ = reports.send((index, r));
    };
    let quality = if step.required {
        fit.chat_quality
    } else {
        WEBP_QUALITY
    };
    let made = webp_encoder(step.size, step.from_original, quality).and_then(|encoder| {
        let ahead = ahead
            .iter()
            .map(|&fit| {
                Ok(Ahead {
                    fit,
                    encoder: webp_encoder(step.size, false, fit.chat_quality)?,
                    slot: None,
                    failed: false,
                })
            })
            .collect::<Result<Vec<_>, MediaError>>()?;
        Ok((encoder, ahead))
    });
    let (encoder, ahead) = match made {
        Ok(made) => {
            report(Report::Ready(Ok(())));
            made
        }
        Err(err) => {
            // The pass stops before sending a frame.
            report(Report::Ready(Err(err)));
            return None;
        }
    };
    let mut s = Scale {
        step,
        encoder: Some(encoder),
        avis: None,
        tiles,
        held: None,
        avis_dropped: false,
        slot: None,
        ahead,
    };
    let mut webp = None;
    let mut frame: u32 = 0;
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Frame {
                set,
                start,
                avis_late,
            } => {
                let mut done = lane_frame(&mut s, &set, start, avis_late, fit, avis_on);
                // Let go of the frame before answering: the pass counts answered frames as freed.
                drop(set);
                #[cfg(test)]
                if fail_at == Some(frame) {
                    done.failure = Some(encode_err("a frame failed on purpose"));
                }
                done.frame = frame;
                frame += 1;
                report(Report::Frame(done));
            }
            Job::DropAvis => {
                s.avis = None;
                s.held = None;
                s.avis_dropped = true;
            }
            Job::Finish { end } => {
                // The last kept frame shows until the loop ends.
                if let (Some(enc), Some((frame, start))) = (&mut s.avis, s.held.take()) {
                    let shown = u32::try_from(end.saturating_sub(start)).unwrap_or(1).max(1);
                    if enc.add_frame(&frame, shown).is_err() {
                        s.avis = None;
                    }
                }
                let bytes = s
                    .encoder
                    .take()
                    .ok_or_else(|| encode_err("finished twice"))
                    .and_then(|enc| enc.finalize(end.max(1)).map_err(encode_err))
                    .map(|d| d.to_vec());
                let ahead = std::mem::take(&mut s.ahead)
                    .into_iter()
                    .map(|copy| {
                        if copy.failed {
                            return Err(encode_err("a frame didn't go in"));
                        }
                        copy.encoder
                            .finalize(end.max(1))
                            .map(|d| d.len())
                            .map_err(encode_err)
                    })
                    .collect();
                let (len, bytes) = match bytes {
                    Ok(bytes) => (Ok(bytes.len()), Some(bytes)),
                    Err(err) => (Err(err), None),
                };
                report(Report::Finish(WebpDone { webp: len, ahead }));
                webp = bytes;
            }
            Job::FinishAvis(go) => {
                let webp = webp.take()?;
                let cancelled = cancel.is_some_and(|flag| flag.load(Ordering::Relaxed));
                let avis = s
                    .avis
                    .take()
                    .filter(|_| go && !cancelled)
                    .map(|enc| enc.finish(Some(&webp)).ok());
                return Some(Made { webp, avis });
            }
        }
    }
    None
}

/// One decoded frame at one size: its WebP, its animated AVIF, and the copies for later passes.
fn lane_frame(
    s: &mut Scale,
    set: &FrameSet,
    start: i32,
    avis_late: bool,
    fit: Fit,
    avis_on: bool,
) -> FrameDone {
    let source = set.source_for(&s.step);
    // Resized once, for this size and its copies alike.
    let mut small: Option<RgbaImage> = None;
    for copy in &mut s.ahead {
        if copy.failed || (s.step.light && !copy.fit.keeps(&mut copy.slot, start)) {
            continue;
        }
        let frame = small.get_or_insert_with(|| source.at(&s.step));
        copy.failed = copy.encoder.add_frame(frame.as_raw(), start).is_err();
    }
    let mut done = FrameDone {
        frame: 0,
        failure: None,
        avis_dropped: s.avis_dropped,
    };
    if s.step.light && !fit.keeps(&mut s.slot, start) {
        return done;
    }
    let small = small.unwrap_or_else(|| source.at(&s.step));
    if let Some(encoder) = &mut s.encoder
        && let Err(err) = encoder.add_frame(small.as_raw(), start)
    {
        done.failure = Some(encode_err(err));
    }
    // The `original` stays lossless WebP only: its pixels are the upload's.
    if avis_on && !s.step.from_original && !s.avis_dropped {
        if avis_late {
            s.avis = None;
            s.held = None;
            s.avis_dropped = true;
        } else {
            avis_frame(s, small, start);
        }
    }
    done.avis_dropped = s.avis_dropped;
    done
}

/// What the sizes have answered about the frames sent so far.
struct Answers {
    /// Frames each size has answered for.
    answered: Vec<u32>,
    /// Whether each size's animated AVIF has stopped, as far as known.
    dropped: Vec<bool>,
    /// The failure of the latest frame (and, within it, of the largest size), as when the sizes
    /// were made one after another.
    failure: Option<((u32, usize), MediaError)>,
}

impl Answers {
    fn new(count: usize) -> Self {
        Self {
            answered: vec![0; count],
            dropped: vec![false; count],
            failure: None,
        }
    }

    fn take(&mut self, i: usize, report: Report) {
        let Report::Frame(done) = report else {
            return;
        };
        self.answered[i] += 1;
        if let Some(err) = done.failure
            && self
                .failure
                .as_ref()
                .is_none_or(|(at, _)| *at < (done.frame, i))
        {
            self.failure = Some(((done.frame, i), err));
        }
        // Once stopped, an AVIF stays stopped.
        self.dropped[i] |= done.avis_dropped;
    }

    /// Takes the answers already in, without waiting.
    fn poll(&mut self, reports: &Receiver<(usize, Report)>) {
        while let Ok((i, report)) = reports.try_recv() {
            self.take(i, report);
        }
    }

    /// Waits until every size has answered for the first `sent` frames.
    fn wait(
        &mut self,
        reports: &Receiver<(usize, Report)>,
        lanes: &[LaneHandle<'_>],
        sent: u32,
    ) -> Result<(), MediaError> {
        while self.answered.iter().any(|&n| n < sent) {
            let (i, report) = next_report(reports, lanes)?;
            self.take(i, report);
        }
        Ok(())
    }
}

/// A size's still files: the still WebP (an animation's first frame; `None` for a still picture,
/// whose WebP is its animated-file slot, unless a lossless one takes its place) and the still AVIF
/// (`None` beside a lossless WebP, which it would only blur).
type Stills = (
    Option<Result<Vec<u8>, MediaError>>,
    Option<Result<Vec<u8>, MediaError>>,
);

/// A size's thread, and where its jobs go.
type LaneHandle<'scope> = (SyncSender<Job>, ScopedJoinHandle<'scope, Option<Made>>);

/// The next report from the sizes' threads. A thread that ended (it panicked: they end only when
/// told) stops the pass instead of leaving it waiting; the scope then passes its panic on.
fn next_report(
    reports: &Receiver<(usize, Report)>,
    lanes: &[LaneHandle<'_>],
) -> Result<(usize, Report), MediaError> {
    loop {
        match reports.recv_timeout(Duration::from_millis(50)) {
            Ok(report) => return Ok(report),
            Err(RecvTimeoutError::Timeout) if lanes.iter().all(|(_, h)| !h.is_finished()) => {}
            // A thread that answered and then ended: its answer is in.
            Err(_) => {
                return reports
                    .try_recv()
                    .map_err(|_| encode_err("a size's thread stopped"));
            }
        }
    }
}

/// How a size's animated AVIF is cut into tiles, and how many threads encode them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tiles {
    /// Part of the file: set by the size alone ([`crate::avis::tiles_for`]), so every machine
    /// makes the same bytes.
    tiles: usize,
    /// Speed only: what the machine can spare.
    threads: usize,
}

/// The tiles of each size's animated AVIF, and the threads for them, so the pass keeps to the
/// machine's threads: one for each size's own thread and one for the decoding, and what is left
/// shared out among the sizes cut into tiles. A small machine encodes the same tiles on fewer
/// threads (one each with nothing spare).
fn tile_plan(steps: &[Step], avis_on: bool, cores: usize) -> Vec<Tiles> {
    let tiles_of = |s: &Step| {
        if avis_on && !s.from_original {
            crate::avis::tiles_for(s.size.0, s.size.1)
        } else {
            1
        }
    };
    let tiled = steps.iter().filter(|s| tiles_of(s) > 1).count().max(1);
    let spare = cores.saturating_sub(steps.len() + 1);
    let each = 1 + spare / tiled;
    steps
        .iter()
        .map(|s| {
            let tiles = tiles_of(s);
            Tiles {
                tiles,
                threads: tiles.min(each),
            }
        })
        .collect()
}

/// One pass over the upload: every file at `profile`'s sizes, the light ones made with `fit`.
/// The sizes are made side by side, one thread each, from one decode; frames are decoded while
/// the sizes make the ones before. `ahead`: later passes whose chat sizes are made here too.
#[allow(clippy::too_many_arguments)]
fn pass(
    bytes: &[u8],
    limits: &Limits,
    profile: &Profile,
    check_only: bool,
    cancel: Option<&AtomicBool>,
    avif_max_pixels: u64,
    fit: Fit,
    ahead: &[Fit],
) -> Result<Encoded, PassError> {
    #[cfg(test)]
    hooks::PASSES.with(|n| n.set(n.get() + 1));
    let cancelled = || cancel.is_some_and(|flag| flag.load(Ordering::Relaxed));
    // Animated AVIF is made only when converting.
    let avis_on = !check_only;
    let cores = cores();
    // The backstop's clock (see [`ANIMATED_AVIF_MAX_TIME`]); nothing else here reads the time.
    let started = Instant::now();
    let late = || started.elapsed() > ANIMATED_AVIF_MAX_TIME;
    std::thread::scope(|scope| {
        let (report_tx, reports) = mpsc::channel::<(usize, Report)>();
        let mut steps: Vec<Step> = Vec::new();
        let mut lanes: Vec<LaneHandle<'_>> = Vec::new();
        let mut answers = Answers::new(0);
        let mut master: Option<(u32, u32)> = None;
        // Whether a size is cut from the upload itself while a master stands in for the rest.
        let mut wants_upload = false;
        // The first frame (the master's when there is one) and, beside a master, the upload's.
        let mut first: Option<RgbaImage> = None;
        let mut first_raw: Option<RgbaImage> = None;
        // Frames held at once, at most.
        let mut in_flight: u32 = 1;
        let mut timestamp: i32 = 0;
        let mut index: u32 = 0;

        let decoded = decode_frames(bytes, limits, &mut |_, frame, delay| {
            if cancelled() {
                return Err(MediaError::Cancelled);
            }
            #[cfg(test)]
            if hooks::CANCEL_AT.with(std::cell::Cell::get) == Some(index)
                && let Some(flag) = cancel
            {
                flag.store(true, Ordering::Relaxed);
            }
            // A profile that wants squares gets the centred square of every frame.
            let frame = square_of(profile, &frame).unwrap_or(frame);
            let (cw, ch) = frame.dimensions();
            let first_frame = lanes.is_empty();
            if first_frame {
                // The check resizes straight from the original: the 72 px file comes out the same
                // size in bytes, without scaling every frame to the master first.
                master = profile.master_size(cw, ch).filter(|_| !check_only);
                steps = profile.steps(cw, ch);
                if check_only {
                    steps.retain(|s| s.required);
                    steps.drain(..steps.len().saturating_sub(1));
                }
                wants_upload = steps.iter().any(|s| s.from_original);
            } else {
                answers.poll(&reports);
                // A size's WebP failed: the pass ends now rather than at the last frame.
                if let Some((_, err)) = &answers.failure {
                    return Err(err.clone());
                }
            }
            // With a master, the frame as uploaded is kept beside it for the `original` size, and
            // only then.
            let set = match master {
                None => FrameSet::Upload(Source::owned(frame)),
                Some(size) => {
                    let mut uploaded = Source::owned(frame);
                    let mastered = Source::owned(uploaded.resize(size));
                    if wants_upload {
                        // The master was filtered from the upload's f32 copy. If no step resizes
                        // the original (the `original` step at the upload's own size copies it),
                        // drop that copy now, so the peak is one copy and not both.
                        if !steps
                            .iter()
                            .any(|s| s.from_original && s.size != uploaded.dimensions())
                        {
                            uploaded.release();
                        }
                        FrameSet::Both { uploaded, mastered }
                    } else {
                        FrameSet::Master(mastered)
                    }
                }
            };
            if first.is_none() {
                match &set {
                    FrameSet::Upload(u) => first = Some(u.frame().clone()),
                    FrameSet::Master(m) => first = Some(m.frame().clone()),
                    FrameSet::Both { uploaded, mastered } => {
                        first_raw = Some(uploaded.frame().clone());
                        first = Some(mastered.frame().clone());
                    }
                }
            }
            if first_frame {
                // As many frames in flight as fit the memory bound.
                in_flight = frames_in_flight(set.bytes(&steps));
                let tiles = tile_plan(&steps, avis_on, cores);
                for (i, step) in steps.iter().enumerate() {
                    let queue = usize::try_from(in_flight).unwrap_or(1) + steps.len();
                    let (tx, rx) = mpsc::sync_channel::<Job>(queue);
                    let reports = report_tx.clone();
                    let setup = Lane {
                        index: i,
                        step: step.clone(),
                        fit,
                        ahead: if step.required && step.max_animated_bytes.is_some() {
                            ahead.to_vec()
                        } else {
                            Vec::new()
                        },
                        avis_on,
                        tiles: tiles[i],
                        cancel,
                        #[cfg(test)]
                        fail_at: hooks::FAIL_AT
                            .with(std::cell::Cell::get)
                            .filter(|&(lane, _)| lane == i)
                            .map(|(_, frame)| frame),
                    };
                    let handle = std::thread::Builder::new()
                        .name(format!("encode-{}", step.stem))
                        .spawn_scoped(scope, move || lane(setup, &rx, &reports))
                        .map_err(encode_err)?;
                    lanes.push((tx, handle));
                }
                answers = Answers::new(lanes.len());
                // Every size's encoders are made before a frame goes out; the first that failed,
                // smallest size first, stops the pass, as when they were made in turn.
                let mut ready: Vec<Option<Result<(), MediaError>>> = vec![None; lanes.len()];
                while ready.iter().any(Option::is_none) {
                    let (i, report) = next_report(&reports, &lanes)?;
                    if let Report::Ready(r) = report {
                        ready[i] = Some(r);
                    }
                }
                for r in ready.into_iter().flatten() {
                    r?;
                }
            }
            let set = Arc::new(set);
            // Keep to the memory bound: wait for the slowest size to let go of older frames.
            if index + 1 > in_flight {
                answers.wait(&reports, &lanes, index + 1 - in_flight)?;
            }
            let shown = crate::shown_ms(delay);
            // The work of the sizes still making an animated AVIF, per frame. A size whose AVIF
            // failed in a frame not yet answered still counts here, so this is the most it can be.
            let per_frame = |dropped: &[bool]| -> u64 {
                steps
                    .iter()
                    .zip(dropped)
                    .filter(|(s, d)| !**d && !s.from_original)
                    .map(|(s, _)| u64::from(s.size.0) * u64::from(s.size.1))
                    .sum()
            };
            if avis_on
                && index > 0
                && per_frame(&answers.dropped) * u64::from(index + 1) > avif_max_pixels
            {
                // Over the budget once this frame is in: the largest size still making an animated
                // AVIF stops (its WebP stands), until the rest fit. The chat sizes go last. Decided
                // on every size's state after the frame before, as when they were made in turn.
                answers.wait(&reports, &lanes, index)?;
                let dropped = &mut answers.dropped;
                loop {
                    let live = || {
                        steps
                            .iter()
                            .zip(dropped.iter())
                            .enumerate()
                            .filter(|(_, (s, d))| !**d && !s.from_original)
                            .map(|(i, (s, _))| (i, u64::from(s.size.0) * u64::from(s.size.1)))
                    };
                    let per_frame: u64 = live().map(|(_, px)| px).sum();
                    if per_frame * u64::from(index + 1) <= avif_max_pixels {
                        break;
                    }
                    let Some((largest, _)) = live().max_by_key(|&(_, px)| px) else {
                        break;
                    };
                    dropped[largest] = true;
                    let _ = lanes[largest].0.send(Job::DropAvis);
                }
            }
            let avis_late = avis_on && late();
            for (tx, _) in &lanes {
                tx.send(Job::Frame {
                    set: Arc::clone(&set),
                    start: timestamp,
                    avis_late,
                })
                .map_err(|_| encode_err("a size's thread stopped"))?;
            }
            index += 1;
            timestamp = timestamp.saturating_add(i32::try_from(shown).unwrap_or(i32::MAX));
            Ok(())
        });
        let (canvas, frames) = decoded?;
        answers.wait(&reports, &lanes, index)?;
        if let Some((_, err)) = answers.failure {
            return Err(err.into());
        }
        let first = first.ok_or_else(|| MediaError::Invalid("no frames".into()))?;
        let animated = frames > 1;
        if cancelled() {
            return Err(MediaError::Cancelled.into());
        }

        // Every size finishes its WebP; the caps are checked smallest first.
        for (tx, _) in &lanes {
            let _ = tx.send(Job::Finish { end: timestamp });
        }
        let mut finished: Vec<Option<WebpDone>> = (0..lanes.len()).map(|_| None).collect();
        for _ in 0..lanes.len() {
            let (i, report) = next_report(&reports, &lanes)?;
            if let Report::Finish(done) = report {
                finished[i] = Some(done);
            }
        }
        let mut kept = vec![true; lanes.len()];
        for (i, (step, done)) in steps.iter().zip(&finished).enumerate() {
            let done = done
                .as_ref()
                .ok_or_else(|| encode_err("a size didn't finish"))?;
            let len = *done.webp.as_ref().map_err(MediaError::clone)?;
            if animated
                && let Some(cap) = step.max_animated_bytes
                && len > cap
            {
                if step.required {
                    return Err(PassError::ChatTooLarge {
                        over: Over {
                            bytes: len,
                            px: step.size.1,
                            cap,
                        },
                        later: later_passes(&steps, &finished, ahead.len()),
                    });
                }
                // Too heavy to animate at this size: its still frame stands in.
                kept[i] = false;
            }
        }

        // The animated AVIF of every size is finished side by side, and listed smallest first,
        // as they were made one by one.
        let go = !late();
        for (tx, _) in &lanes {
            let _ = tx.send(Job::FinishAvis(go));
        }
        let mut made_all = Vec::with_capacity(lanes.len());
        for (_, handle) in lanes {
            match handle.join() {
                Ok(made) => made_all.push(made.ok_or_else(|| encode_err("a size made no file"))?),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        // Past the backstop while finishing: none is kept.
        let in_time = !late();
        let mut webp = Vec::new();
        let mut animated_avif = Vec::new();
        for (i, made) in made_all.into_iter().enumerate() {
            let step = &steps[i];
            // Listed only when no larger than the animated WebP at this size and at least as
            // close to the source (luma PSNR).
            let avis = made
                .avis
                .flatten()
                .filter(|done| in_time && done.beats_webp())
                .map(|done| done.bytes);
            if !kept[i] {
                continue;
            }
            webp.push(Variant {
                name: name(&step.stem, Kind::Webp, false),
                kind: Kind::Webp,
                scale: step.scale,
                width: step.size.0,
                height: step.size.1,
                is_static: false,
                bytes: made.webp,
            });
            if animated && let Some(bytes) = avis {
                animated_avif.push(Variant {
                    name: name(&step.stem, Kind::Avif, false),
                    kind: Kind::Avif,
                    scale: step.scale,
                    width: step.size.0,
                    height: step.size.1,
                    is_static: false,
                    bytes,
                });
            }
        }
        if cancelled() {
            return Err(MediaError::Cancelled.into());
        }
        if check_only {
            return Ok(Encoded {
                canvas,
                frames,
                animated,
                webp,
                avif: Vec::new(),
            });
        }

        // The still files of every size, side by side on at most one thread per core.
        let first_src = Source::new(&first);
        let raw_src = first_raw.as_ref().map(Source::new);
        // A still picture's own WebP lengths, which a lossless file has to match.
        let lossy: Vec<usize> = if animated {
            Vec::new()
        } else {
            webp.iter().map(|v| v.bytes.len()).collect()
        };
        let stills = still_files(&steps, &lossy, &first_src, raw_src.as_ref(), cancel);
        let mut avif = animated_avif;
        for (i, (step, (still_webp, still_avif))) in steps.iter().zip(stills).enumerate() {
            if let Some(bytes) = still_webp {
                if !animated {
                    webp[i].bytes = bytes?;
                    continue;
                }
                webp.push(Variant {
                    name: name(&step.stem, Kind::Webp, true),
                    kind: Kind::Webp,
                    scale: step.scale,
                    width: step.size.0,
                    height: step.size.1,
                    is_static: true,
                    bytes: bytes?,
                });
            }
            let Some(bytes) = still_avif else {
                continue;
            };
            let bytes = bytes?;
            // The still WebP at this size (the picture itself, or an animation's first frame).
            let webp_name = name(&step.stem, Kind::Webp, animated);
            let webp_len = webp
                .iter()
                .find(|v| v.name == webp_name)
                .map(|v| v.bytes.len());
            if !avif_still_pays(bytes.len(), webp_len) {
                continue;
            }
            avif.push(Variant {
                name: name(&step.stem, Kind::Avif, animated),
                kind: Kind::Avif,
                scale: step.scale,
                width: step.size.0,
                height: step.size.1,
                is_static: animated,
                bytes,
            });
        }

        Ok(Encoded {
            canvas,
            frames,
            animated,
            webp,
            avif,
        })
    })
}

/// The still files of every size (see [`Stills`]), in size order, made on at most one thread per
/// core. `lossy`: the lengths of a still picture's WebP files, one a size; empty for an animation.
/// Each is cut from the first frame (`raw`, the upload's, for `original` beside a master).
/// A size not started once `cancel` is set comes back [`MediaError::Cancelled`].
fn still_files(
    steps: &[Step],
    lossy: &[usize],
    first: &Source<'_>,
    raw: Option<&Source<'_>>,
    cancel: Option<&AtomicBool>,
) -> Vec<Stills> {
    let next = AtomicUsize::new(0);
    let animated = lossy.is_empty();
    let one = |i: usize, step: &Step| -> Stills {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return (
                animated.then_some(Err(MediaError::Cancelled)),
                Some(Err(MediaError::Cancelled)),
            );
        }
        let source = match (raw, step.from_original) {
            (Some(raw), true) => raw,
            _ => first,
        };
        let small = source.at(step);
        let webp = animated.then(|| webp_still(&small, step.from_original));
        if step.crisp {
            let most = match &webp {
                Some(Ok(bytes)) => Some(bytes.len()),
                Some(Err(_)) => None,
                None => lossy.get(i).copied(),
            };
            if let Ok(exact) = webp_still(&small, true)
                && most.is_some_and(|most| exact.len() <= most)
            {
                return (Some(Ok(exact)), None);
            }
        }
        (webp, Some(avif_still(&small)))
    };
    // ravif still splits each AVIF over rayon's shared pool (one thread per core), as it always
    // did: one thread each would change its bytes. So for this short step up to twice the cores
    // can be busy.
    let threads = cores().min(steps.len()).max(1);
    let mut out: Vec<(usize, Stills)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut made = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(step) = steps.get(i) else {
                            return made;
                        };
                        made.push((i, one(i, step)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, s)| s).collect()
}

/// How each later pass would do at the chat sizes, from the copies this pass made of them: the
/// first chat size over its cap, smallest first, as that pass would report it.
fn later_passes(steps: &[Step], finished: &[Option<WebpDone>], count: usize) -> Vec<Later> {
    (0..count)
        .map(|k| {
            for (step, done) in steps.iter().zip(finished) {
                let (Some(cap), true) = (step.max_animated_bytes, step.required) else {
                    continue;
                };
                match done.as_ref().and_then(|d| d.ahead.get(k)) {
                    Some(Ok(len)) if *len > cap => {
                        return Later::Over(Over {
                            bytes: *len,
                            px: step.size.1,
                            cap,
                        });
                    }
                    Some(Ok(_)) => {}
                    _ => return Later::Unknown,
                }
            }
            Later::Fits
        })
        .collect()
}

/// The largest centred square of `frame` when `profile` crops to squares and the frame isn't one.
fn square_of(profile: &Profile, frame: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = frame.dimensions();
    if !profile.crop_square || w == h {
        return None;
    }
    let side = w.min(h);
    let (x, y) = ((w - side) / 2, (h - side) / 2);
    Some(image::imageops::crop_imm(frame, x, y, side, side).to_image())
}

/// Feeds one kept frame at a size, starting at `start` ms, to its animated AVIF. The frame before
/// it is added now that its length is known; the encoder is made once a second frame shows the
/// picture is animated. An AVIF that fails is dropped; the WebP files don't depend on it.
fn avis_frame(s: &mut Scale, small: RgbaImage, start: i32) {
    if let Some((prev, prev_start)) = s.held.take() {
        let shown = u32::try_from(start.saturating_sub(prev_start))
            .unwrap_or(1)
            .max(1);
        if s.avis.is_none() {
            let (w, h) = s.step.size;
            let Tiles { tiles, threads } = s.tiles;
            s.avis = AvisEncoder::new_tiled(
                w,
                h,
                AVIF_ANIMATED_QUALITY,
                AVIF_ANIMATED_SPEED,
                tiles,
                threads,
            )
            .ok();
        }
        let added = s
            .avis
            .as_mut()
            .is_some_and(|enc| enc.add_frame(&prev, shown).is_ok());
        if !added {
            s.avis = None;
            s.avis_dropped = true;
            return;
        }
    }
    s.held = Some((small, start));
}
