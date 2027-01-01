//! Checking an uploaded image: what format it really is, that it decodes, and
//! that it stays inside the limits, frame by frame, so a small file can't expand into gigabytes.
//! Also its dHash, for the near-duplicate blocklist.
//!
//! Inputs: PNG, APNG, GIF, WebP and AVIF (still and animated), and JPEG (still). SVG and video are
//! refused.
//!
//! Written for emotes, but nothing here is emote-specific, so cosmetic badge art can use it.

use std::borrow::Cow;
use std::io::Cursor;

use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, Frame, ImageDecoder, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Png,
    Gif,
    Webp,
    /// Still only; no alpha.
    Jpeg,
    Avif,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Jpeg => "image/jpeg",
            Self::Avif => "image/avif",
        }
    }
}

/// The file size cap of [`Limits::default`] (cosmetic pictures): 5 MB.
pub const DEFAULT_MAX_BYTES: usize = 5 * 1024 * 1024;
/// The file size cap of a badge picture ([`Limits::badge`]): 24 MB, the same for everyone who may upload
/// one (ADR 0115).
pub const BADGE_MAX_BYTES: usize = 24 * 1024 * 1024;
/// The file size cap of a paint picture ([`Limits::paint`]): 8 MB.
pub const PAINT_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Frames shorter than this show for 100 ms, as browsers do with GIFs. It is the emote rule of
/// at most 50 fps ([`EmoteRules::MAX_FPS`]): no frame is ever shown for less.
pub const MIN_DELAY_MS: u32 = EmoteRules::MIN_FRAME_MS;

/// No frame is shown for longer than a minute: a thousand of them still fit the clocks (`i32`) of
/// the formats we write.
pub const MAX_DELAY_MS: u32 = 60_000;

/// How long a frame with `delay` ms shows: as browsers show it, up to [`MAX_DELAY_MS`].
pub fn shown_ms(delay: u32) -> u32 {
    if delay < MIN_DELAY_MS {
        100
    } else {
        delay.min(MAX_DELAY_MS)
    }
}

/// Upload limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub max_bytes: usize,
    pub max_side: u32,
    pub max_frames: u32,
    /// Width × height × frames, all frames together: the cap on decoding work.
    pub max_total_pixels: u64,
    /// How long one run of an animation may last, as shown (see [`shown_ms`]).
    pub max_duration_ms: u64,
    /// A picture wider than this many times its height is refused (emotes, 4); `None`: no rule.
    pub max_aspect: Option<u32>,
    /// A picture taller than this many times its width is refused (emotes, 8, so 1:8); `None`:
    /// no rule.
    pub max_tall: Option<u32>,
}

impl Default for Limits {
    /// The cosmetic default, as configured (`CYEX_TV_LIMIT_DEFAULT_*`, see [`config`]).
    fn default() -> Self {
        config::MediaConfig::current().default
    }
}

impl Limits {
    /// The built-in cosmetic default.
    pub fn builtin_default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BYTES,
            max_side: 1000,
            max_frames: 1000,
            max_total_pixels: 100_000_000,
            max_duration_ms: u64::MAX,
            max_aspect: None,
            max_tall: None,
        }
    }

    /// An emote upload's limits: [`EmoteRules`], fixed, the same for everyone. The API checks
    /// uploads with these and the worker decodes the originals with them, so the two always agree.
    pub const fn emote() -> Self {
        EmoteRules::limits()
    }

    /// The limits an *existing* emote original is decoded under again (the worker's transcodes):
    /// [`Self::emote`] without the shape rules (4:1 wide, 1:8 tall) and the longest run. They are
    /// checked only when a file is uploaded (the API), so an original that is already stored,
    /// whatever its shape and length, can always be made again; the other rules stay.
    pub const fn emote_original() -> Self {
        let mut l = EmoteRules::limits();
        l.max_aspect = None;
        l.max_tall = None;
        l.max_duration_ms = u64::MAX;
        l
    }

    /// A badge picture's limits (the size ladder of cyex badges): up to 24 MB; an animation at most
    /// 500 frames, 10 seconds, and width × height × frames at most 131 MP (512×512 × 500 frames
    /// fits; ADR 0058). A side is
    /// decoded up to 2048 px so a badge made before the 512 px cap can be made again; the API
    /// refuses an upload over 512 px (a badge keeps its original size, up to 512).
    pub fn badge() -> Self {
        config::MediaConfig::current().badge
    }

    /// The built-in badge limits.
    pub fn builtin_badge() -> Self {
        Self {
            max_bytes: BADGE_MAX_BYTES,
            max_side: 2048,
            max_frames: 500,
            max_total_pixels: 512 * 512 * 500,
            max_duration_ms: 10_000,
            max_aspect: None,
            max_tall: None,
        }
    }

    /// A paint picture's limits: up to 8 MB, and the badge rules (an animation at most 500 frames, 10
    /// seconds and 131 MP of frames) with a side up to 4096 px, so a 512 px tall picture can be 8:1
    /// (the shape rules, at least 64 px tall and at most 8:1, are the API's).
    pub fn paint() -> Self {
        config::MediaConfig::current().paint
    }

    /// The built-in paint limits.
    pub fn builtin_paint() -> Self {
        Self {
            max_bytes: PAINT_MAX_BYTES,
            max_side: 4096,
            ..Self::builtin_badge()
        }
    }
}

/// The emote upload rules: fixed, the same for everyone whoever uploads. Nothing here is read from
/// a role or the environment (ADR 0031). The API checks uploads with them (`POST /v1/emotes`), the
/// worker checks the original again before it makes files, and the public `limits` query reports
/// these numbers.
#[derive(Clone, Copy, Debug)]
pub struct EmoteRules;

impl EmoteRules {
    /// Neither side is longer than this many px.
    pub const MAX_SIDE: u32 = 1000;
    /// The file is at most this many bytes (8 MB).
    pub const MAX_BYTES: usize = 8 * 1024 * 1024;
    /// An animation has at most this many frames.
    pub const MAX_FRAMES: u32 = 1000;
    /// At most this many frames a second.
    pub const MAX_FPS: u32 = 50;
    /// No frame shows for less than this many ms (`1000 / MAX_FPS`). A GIF frame with a shorter
    /// delay (0 or 10 ms) isn't refused: browsers show it for 100 ms ([`shown_ms`]), so the rate
    /// never goes over [`Self::MAX_FPS`].
    pub const MIN_FRAME_MS: u32 = 1000 / Self::MAX_FPS;
    /// Width is at most this many times the height (4:1).
    pub const MAX_ASPECT: u32 = 4;
    /// Height is at most this many times the width (1:8). Checked for new uploads only: an
    /// emote stored before the rule keeps its shape and is made again as it is.
    pub const MAX_TALL: u32 = 8;
    /// One run of an animation lasts at most this long (30 s), as shown, so whoever reviews it sees
    /// all of it. Checked for new uploads only, like the shape.
    pub const MAX_DURATION_MS: u64 = 30_000;

    /// The limits an emote is decoded under. The cap on width × height × frames is exactly what
    /// the rules allow (1000 × 1000 px, 1000 frames), so no sixth rule hides behind them.
    pub const fn limits() -> Limits {
        Limits {
            max_bytes: Self::MAX_BYTES,
            max_side: Self::MAX_SIDE,
            max_frames: Self::MAX_FRAMES,
            max_total_pixels: (Self::MAX_SIDE as u64)
                * (Self::MAX_SIDE as u64)
                * (Self::MAX_FRAMES as u64),
            max_duration_ms: Self::MAX_DURATION_MS,
            max_aspect: Some(Self::MAX_ASPECT),
            max_tall: Some(Self::MAX_TALL),
        }
    }
}

/// The profile picture rules (ADR 0051): fixed, the same for every subscriber, like the emote
/// rules. Nothing here is read from a role or the environment. A picture of any shape is
/// accepted; the worker cuts it to its centred square.
#[derive(Clone, Copy, Debug)]
pub struct AvatarRules;

impl AvatarRules {
    /// The file is at most this many bytes (8 MB).
    pub const MAX_BYTES: usize = 8 * 1024 * 1024;
    /// Neither side is longer than this many px.
    pub const MAX_SIDE: u32 = 2048;
    /// An animation has at most this many frames.
    pub const MAX_FRAMES: u32 = 250;
    /// One run of an animation lasts at most this long, as shown.
    pub const MAX_DURATION_MS: u64 = 15_000;
    /// Width × height × frames, all frames together.
    pub const MAX_TOTAL_PIXELS: u64 = 150_000_000;

    pub const fn limits() -> Limits {
        Limits {
            max_bytes: Self::MAX_BYTES,
            max_side: Self::MAX_SIDE,
            max_frames: Self::MAX_FRAMES,
            max_total_pixels: Self::MAX_TOTAL_PIXELS,
            max_duration_ms: Self::MAX_DURATION_MS,
            max_aspect: None,
            max_tall: None,
        }
    }
}

/// What a client hears about a file over `limits.max_bytes`.
pub fn too_large_message(limits: &Limits) -> String {
    format!(
        "File exceeds the {} MB upload limit.",
        limits.max_bytes / (1024 * 1024)
    )
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum MediaError {
    /// Not a format we take (SVG, video, anything else).
    #[error("{0}")]
    Unsupported(Cow<'static, str>),
    /// Over a limit.
    #[error("{0}")]
    TooLarge(String),
    /// The wrong shape: wider than the emote rule's 4:1 or taller than its 1:8.
    #[error("{0}")]
    BadShape(String),
    /// Says it is an image but doesn't decode.
    #[error("the image doesn't decode: {0}")]
    Invalid(String),
    /// Decoded, but an encoder failed (ours to fix, not the uploader's).
    #[error("encoding failed: {0}")]
    Encode(String),
    /// Stopped on request (the worker's time limit passed); nothing is wrong with the image.
    #[error("cancelled")]
    Cancelled,
}

impl MediaError {
    /// For a file that ended the process reading it, or ran out of the memory or time it may take.
    pub fn too_much() -> Self {
        Self::TooLarge(
            "This file takes too much work to read. Save it again as a plain PNG, GIF or WebP and try that."
                .to_owned(),
        )
    }
}

/// A 1 × 1 px PNG, to try out a process that reads pictures.
pub const DOT: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\x0bIDATx\xdac\xf8\x0f\x04\0\x09\xfb\x03\xfdh\xfa\x1c\xcc\0\0\0\0IEND\xaeB`\x82";

/// What a valid image is.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub animated: bool,
    /// Left out when this is sent to another process.
    #[serde(skip)]
    pub first_frame: RgbaImage,
    /// The dHash of every frame, in order, without repeats. The first is the first frame's. A
    /// frame with colours nobody sees also has the one that counts them, after its own.
    pub frame_hashes: Vec<u64>,
    /// A SHA-256 of the decoded pixels (see [`pixel_hash`]): the same for two files that show
    /// exactly the same picture, whatever format or compression they are saved in.
    pub pixel_hash: [u8; 32],
}

/// The format by magic bytes, never by name or declared type.
pub fn sniff(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Format::Png);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(Format::Gif);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(Format::Webp);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Format::Jpeg);
    }
    if is_avif(bytes) {
        return Some(Format::Avif);
    }
    None
}

/// Whether the file says it is AVIF: as its main brand or, as some encoders write it, among the
/// brands it is compatible with, under a general HEIF main brand. HEIC and video name others.
fn is_avif(bytes: &[u8]) -> bool {
    let avif = |brand: &[u8]| matches!(brand, b"avif" | b"avis");
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    avif(&bytes[8..12])
        || (matches!(&bytes[8..12], b"mif1" | b"msf1" | b"miaf")
            && bytes
                .get(16..size.min(bytes.len()))
                .is_some_and(|brands| brands.as_chunks::<4>().0.iter().any(|b| avif(b))))
}

fn invalid(err: impl std::fmt::Display) -> MediaError {
    MediaError::Invalid(err.to_string())
}

/// Checks the canvas before anything is decoded.
fn check_side(width: u32, height: u32, limits: &Limits) -> Result<(), MediaError> {
    if width == 0 || height == 0 {
        return Err(MediaError::Invalid("the image has no pixels".into()));
    }
    if width > limits.max_side || height > limits.max_side {
        return Err(MediaError::TooLarge(format!(
            "{width}×{height} px is over the {0}×{0} px limit",
            limits.max_side
        )));
    }
    if let Some(aspect) = limits.max_aspect
        && u64::from(width) > u64::from(height) * u64::from(aspect)
    {
        return Err(MediaError::BadShape(format!(
            "Emotes can be at most {aspect} times as wide as they are tall ({aspect}:1). This file is {width}×{height} px."
        )));
    }
    if let Some(tall) = limits.max_tall
        && u64::from(height) > u64::from(width) * u64::from(tall)
    {
        return Err(MediaError::BadShape(format!(
            "Emotes can be at most {tall} times as tall as they are wide (1:{tall}). This file is {width}×{height} px."
        )));
    }
    Ok(())
}

/// The decoders' allocation cap for `limits`: a frame of the biggest picture they allow (a side
/// squared, but never more pixels than `max_total_pixels`) in RGBA, twice over for the decoders'
/// own buffers, and at least 64 MB (what a 2048 px badge needs). It grows with a role's raised
/// side, up to the ceiling in [`config`], and no further.
fn decoder_limits(limits: &Limits) -> image::Limits {
    const FLOOR: u64 = 64 * 1024 * 1024;
    let side = u64::from(limits.max_side);
    let frame = (side * side).min(limits.max_total_pixels) * 4 * 2;
    let mut l = image::Limits::default();
    l.max_alloc = Some(frame.max(FLOOR));
    l
}

/// A PNG decoder under `limits` from the start: it unpacks the colour profile while it opens the
/// file, before `set_limits` could be called. A profile over the cap is left out.
fn png_decoder<'a>(
    bytes: &'a [u8],
    limits: &Limits,
) -> Result<PngDecoder<Cursor<&'a [u8]>>, MediaError> {
    PngDecoder::with_limits(Cursor::new(bytes), decoder_limits(limits)).map_err(invalid)
}

/// An image's canvas, read from its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Canvas {
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

/// Called with each decoded frame (full canvas, RGBA) and how long it shows, in milliseconds
/// (0 for a still image).
pub type OnFrame<'f> = dyn FnMut(&Canvas, RgbaImage, u32) -> Result<(), MediaError> + 'f;

fn too_many_frames(limits: &Limits) -> MediaError {
    MediaError::TooLarge(format!(
        "Animation exceeds the limit of {} frames.",
        limits.max_frames
    ))
}

fn too_many_pixels(limits: &Limits) -> MediaError {
    MediaError::TooLarge(format!(
        "Animation is too large to process: total pixels (width × height × frames) exceed {} MP.",
        limits.max_total_pixels / 1_000_000
    ))
}

fn too_long(limits: &Limits) -> MediaError {
    MediaError::TooLarge(format!(
        "Animation exceeds the maximum duration of {} seconds.",
        limits.max_duration_ms / 1000
    ))
}

/// Walks the frames, stopping as soon as a limit is passed.
fn walk<'a>(
    iter: impl Iterator<Item = Result<Frame, MediaError>> + 'a,
    canvas: &Canvas,
    limits: &Limits,
    on_frame: &mut OnFrame<'_>,
) -> Result<u32, MediaError> {
    let per_frame = u64::from(canvas.width) * u64::from(canvas.height);
    let mut count: u32 = 0;
    let mut duration: u64 = 0;
    for frame in iter {
        let frame = frame?;
        count += 1;
        if count > limits.max_frames {
            return Err(too_many_frames(limits));
        }
        if u64::from(count) * per_frame > limits.max_total_pixels {
            return Err(too_many_pixels(limits));
        }
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay = numer.checked_div(denom).unwrap_or(0);
        duration += u64::from(shown_ms(delay));
        if duration > limits.max_duration_ms {
            return Err(too_long(limits));
        }
        on_frame(canvas, frame.into_buffer(), delay)?;
    }
    if count == 0 {
        return Err(MediaError::Invalid("the animation has no frames".into()));
    }
    Ok(count)
}

/// What a GIF's frames ask to be decoded, read from the block headers alone: how many frames, and
/// the pixels of their own rectangles together. A rectangle may be far bigger than the canvas, and
/// the decoder allocates and unpacks all of it, so the canvas alone says nothing about the work.
/// `None` when the blocks don't follow each other to the end: then the decoder may find other
/// frames than these.
fn gif_work(bytes: &[u8]) -> Option<(u32, u64)> {
    /// The colour table's size from a packed field, when its flag is set.
    fn table(packed: u8) -> usize {
        if packed & 0x80 == 0 {
            0
        } else {
            3 << ((packed & 7) + 1)
        }
    }
    /// Past the data sub-blocks at `pos`: each its length and that many bytes, ending at a 0.
    fn past_blocks(bytes: &[u8], mut pos: usize) -> usize {
        while let Some(len) = bytes.get(pos).copied() {
            pos += 1 + usize::from(len);
            if len == 0 {
                break;
            }
        }
        pos
    }
    let (mut frames, mut pixels) = (0u32, 0u64);
    let mut pos = 13 + bytes.get(10).copied().map_or(0, table);
    loop {
        match bytes.get(pos) {
            // An extension: its label, then its data.
            Some(0x21) => pos = past_blocks(bytes, pos + 2),
            // A frame: left, top, width, height, packed; its colours, the code size, its data.
            Some(0x2c) => {
                let Some(head) = bytes.get(pos + 1..pos + 10) else {
                    break;
                };
                let side = |at: usize| u64::from(u16::from_le_bytes([head[at], head[at + 1]]));
                frames = frames.saturating_add(1);
                pixels = pixels.saturating_add(side(4) * side(6));
                let data = pos + 10 + table(head[8]) + 1;
                // No data: the decoder doesn't take this 0 for the end of the frame.
                if bytes.get(data) == Some(&0) {
                    return None;
                }
                pos = past_blocks(bytes, data);
            }
            Some(0) => pos += 1,
            // The end, or a file cut short.
            Some(0x3b) | None => break,
            Some(_) => return None,
        }
    }
    Some((frames, pixels))
}

/// The largest canvas libwebp's animation decoder (through `webp-animation`) takes, in pixels.
const LIBWEBP_MAX_CANVAS: u64 = 3840 * 2160;

/// The chunks in `bytes`: each its name and its content, the last cut at the end.
fn webp_chunks(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let (name, rest) = bytes.split_at_checked(4)?;
        let (size, rest) = rest.split_first_chunk::<4>()?;
        let size = u32::from_le_bytes(*size) as usize;
        bytes = rest
            .get(size.saturating_add(size & 1)..)
            .unwrap_or_default();
        Some((name, rest.get(..size).unwrap_or(rest)))
    })
}

/// How many frames (`ANMF` chunks) an animated WebP declares, read from the chunk headers alone.
fn webp_frame_count(bytes: &[u8]) -> u32 {
    let frames = webp_chunks(bytes.get(12..).unwrap_or_default())
        .filter(|(name, _)| *name == b"ANMF")
        .count();
    u32::try_from(frames).unwrap_or(u32::MAX)
}

/// Whether every lossy picture in a WebP has the size its frame, or the canvas, says. The
/// decoder makes room for what the picture's own header says and compares the two afterwards.
fn webp_sizes_agree(bytes: &[u8], canvas: (u32, u32)) -> bool {
    /// A little-endian number of up to four bytes; 0 where the file ends.
    fn number(bytes: &[u8], at: std::ops::Range<usize>) -> u32 {
        let bytes = bytes.get(at).unwrap_or_default();
        bytes.iter().rev().fold(0, |n, &b| (n << 8) | u32::from(b))
    }
    let agree = |chunks: &[u8], size: (u32, u32)| {
        webp_chunks(chunks)
            .filter(|(name, _)| *name == b"VP8 ")
            .all(|(_, data)| (number(data, 6..8) & 0x3fff, number(data, 8..10) & 0x3fff) == size)
    };
    let file = bytes.get(12..).unwrap_or_default();
    agree(file, canvas)
        && webp_chunks(file)
            .filter(|(name, _)| *name == b"ANMF")
            .all(|(_, frame)| {
                let size = (number(frame, 6..9) + 1, number(frame, 9..12) + 1);
                agree(frame.get(16..).unwrap_or_default(), size)
            })
}

/// The frames of an animated WebP, composited by libwebp's own animation decoder, one at a time.
///
/// Not `image`'s WebP decoder: it doesn't clear a frame's rectangle when the frame says "dispose
/// to background" (it clears only to a background colour the caller sets, and none is set by
/// default), and it clears an opaque frame's rectangle with the wrong row stride, so animations
/// made of sub-rectangles (the usual shape from other emote sites) kept every earlier frame. libwebp
/// clears to transparent, ignoring the file's background colour, as browsers do.
///
/// A frame that doesn't decode ends libwebp's iterator early; that is an error here, not a
/// shorter animation.
pub(crate) fn libwebp_frames(
    bytes: &[u8],
) -> Result<impl Iterator<Item = Result<Frame, MediaError>> + '_, MediaError> {
    let expected = webp_frame_count(bytes);
    let decoder = webp_animation::Decoder::new_with_options(
        bytes,
        webp_animation::DecoderOptions {
            // The worker runs jobs side by side; one thread each.
            use_threads: false,
            color_mode: webp_animation::ColorMode::Rgba,
        },
    )
    .map_err(|err| invalid(format!("{err:?}")))?;
    let mut frames = decoder.into_iter();
    let mut seen: u32 = 0;
    let mut last_timestamp: i32 = 0;
    let mut done = false;
    Ok(std::iter::from_fn(move || {
        if done {
            return None;
        }
        let Some(frame) = frames.next() else {
            done = true;
            return (seen < expected).then(|| {
                Err(MediaError::Invalid(format!(
                    "frame {} of {expected} is broken",
                    seen + 1
                )))
            });
        };
        seen += 1;
        // libwebp gives each frame's end time; its delay is the step from the one before.
        let delay = u32::try_from(frame.timestamp().saturating_sub(last_timestamp)).unwrap_or(0);
        last_timestamp = frame.timestamp();
        let (width, height) = frame.dimensions();
        let Some(buffer) = RgbaImage::from_raw(width, height, frame.data().to_vec()) else {
            done = true;
            return Some(Err(MediaError::Invalid(
                "a frame has the wrong size".into(),
            )));
        };
        Some(Ok(Frame::from_parts(
            buffer,
            0,
            0,
            image::Delay::from_numer_denom_ms(delay, 1),
        )))
    }))
}

fn still(
    decoder: impl ImageDecoder,
    canvas: &Canvas,
    on_frame: &mut OnFrame<'_>,
) -> Result<u32, MediaError> {
    let image = DynamicImage::from_decoder(decoder).map_err(invalid)?;
    on_frame(canvas, image.to_rgba8(), 0)?;
    Ok(1)
}

/// Decodes all of an image under `limits`, frame by frame, without keeping the frames: each goes
/// to `on_frame` and is dropped. Returns the canvas and the number of frames.
pub fn decode_frames(
    bytes: &[u8],
    limits: &Limits,
    on_frame: &mut OnFrame<'_>,
) -> Result<(Canvas, u32), MediaError> {
    if bytes.len() > limits.max_bytes {
        return Err(MediaError::TooLarge(too_large_message(limits)));
    }
    let format = sniff(bytes).ok_or(MediaError::Unsupported(Cow::Borrowed(
        "Upload PNG, APNG, GIF, WebP, AVIF, or JPEG. SVG and video aren't supported.",
    )))?;
    let canvas = |width, height| Canvas {
        format,
        width,
        height,
    };
    match format {
        Format::Avif => avif_in::decode(bytes, limits, on_frame),
        Format::Png => {
            let decoder = png_decoder(bytes, limits)?;
            let (width, height) = decoder.dimensions();
            check_side(width, height, limits)?;
            let c = canvas(width, height);
            let count = if decoder.is_apng().map_err(invalid)? {
                let apng = decoder.apng().map_err(invalid)?;
                walk(
                    apng.into_frames().map(|f| f.map_err(invalid)),
                    &c,
                    limits,
                    on_frame,
                )?
            } else {
                still(decoder, &c, on_frame)?
            };
            Ok((c, count))
        }
        Format::Gif => {
            // Too much work stops here, before anything is decoded.
            let (frames, pixels) =
                gif_work(bytes).ok_or_else(|| invalid("the GIF's blocks don't add up"))?;
            if frames > limits.max_frames {
                return Err(too_many_frames(limits));
            }
            if pixels > limits.max_total_pixels {
                return Err(too_many_pixels(limits));
            }
            let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(invalid)?;
            decoder
                .set_limits(decoder_limits(limits))
                .map_err(invalid)?;
            let (width, height) = decoder.dimensions();
            check_side(width, height, limits)?;
            let c = canvas(width, height);
            let count = walk(
                decoder.into_frames().map(|f| f.map_err(invalid)),
                &c,
                limits,
                on_frame,
            )?;
            Ok((c, count))
        }
        Format::Jpeg => {
            let mut decoder = JpegDecoder::new(Cursor::new(bytes)).map_err(invalid)?;
            decoder
                .set_limits(decoder_limits(limits))
                .map_err(invalid)?;
            let (width, height) = decoder.dimensions();
            check_side(width, height, limits)?;
            let c = canvas(width, height);
            let count = still(decoder, &c, on_frame)?;
            Ok((c, count))
        }
        Format::Webp => {
            let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(invalid)?;
            decoder
                .set_limits(decoder_limits(limits))
                .map_err(invalid)?;
            let (width, height) = decoder.dimensions();
            check_side(width, height, limits)?;
            if !webp_sizes_agree(bytes, (width, height)) {
                return Err(invalid("a picture isn't the size the WebP says"));
            }
            let c = canvas(width, height);
            let count = if decoder.has_animation() {
                // The frame count is in the chunk headers: too many stops here, before decoding.
                if webp_frame_count(bytes) > limits.max_frames {
                    return Err(too_many_frames(limits));
                }
                if u64::from(width) * u64::from(height) <= LIBWEBP_MAX_CANVAS {
                    walk(libwebp_frames(bytes)?, &c, limits, on_frame)?
                } else {
                    // Past libwebp's animation decoder's canvas cap (only a very large paint
                    // gets here): `image`'s decoder, with "dispose to background" clearing to
                    // transparent, which it doesn't do unless told.
                    decoder
                        .set_background_color(image::Rgba([0, 0, 0, 0]))
                        .map_err(invalid)?;
                    walk(
                        decoder.into_frames().map(|f| f.map_err(invalid)),
                        &c,
                        limits,
                        on_frame,
                    )?
                }
            } else {
                still(decoder, &c, on_frame)?
            };
            Ok((c, count))
        }
    }
}

/// Validates an upload by decoding all of it under `limits`. Keeps the first frame and the dHash
/// of every frame (so a blocked image can't hide behind a harmless first frame).
pub fn probe(bytes: &[u8], limits: &Limits) -> Result<Probe, MediaError> {
    let mut first: Option<RgbaImage> = None;
    let mut frame_hashes: Vec<u64> = Vec::new();
    let mut pixels = PixelHasher::default();
    let (canvas, frames) = decode_frames(bytes, limits, &mut |_, frame, _| {
        pixels.add(&frame);
        for hash in frame_dhashes(&frame) {
            if !frame_hashes.contains(&hash) {
                frame_hashes.push(hash);
            }
        }
        if first.is_none() {
            first = Some(frame);
        }
        Ok(())
    })?;
    let first_frame = first.ok_or_else(|| MediaError::Invalid("no frames".into()))?;
    Ok(Probe {
        format: canvas.format,
        width: canvas.width,
        height: canvas.height,
        frames,
        // A one-frame "animation" is a still image.
        animated: frames > 1,
        first_frame,
        frame_hashes,
        pixel_hash: pixels.finish(),
    })
}

/// How many bytes [`PixelHasher`] cleans and hashes at a time: whole pixels.
const HASH_PIECE: usize = 64 * 1024;

/// Hashes the decoded frames in order. Pixels that are fully transparent count as one value,
/// so the colour a tool left under them doesn't make two identical pictures differ.
#[derive(Default)]
struct PixelHasher {
    hasher: Sha256,
    scratch: Vec<u8>,
}

impl PixelHasher {
    fn add(&mut self, frame: &RgbaImage) {
        self.hasher.update(frame.width().to_le_bytes());
        self.hasher.update(frame.height().to_le_bytes());
        // In pieces: a copy of a whole 4096 x 4096 frame would be 64 MB.
        for piece in frame.as_raw().chunks(HASH_PIECE) {
            self.scratch.clear();
            self.scratch.extend_from_slice(piece);
            let (pixels, _) = self.scratch.as_chunks_mut::<4>();
            for px in pixels {
                if px[3] == 0 {
                    *px = [0; 4];
                }
            }
            self.hasher.update(&self.scratch);
        }
    }

    fn finish(self) -> [u8; 32] {
        self.hasher.finalize().into()
    }
}

/// The pixel hash of a single image (what [`Probe::pixel_hash`] is for a one-frame file).
pub fn pixel_hash(image: &RgbaImage) -> [u8; 32] {
    let mut hasher = PixelHasher::default();
    hasher.add(image);
    hasher.finish()
}

/// Pixels with less alpha than this can't be seen on a chat's background.
const VISIBLE_ALPHA: u8 = 16;

/// `image` with the pixels nobody sees made black: tools leave any colour under them.
fn seen(image: &RgbaImage) -> Cow<'_, RgbaImage> {
    let hidden = |px: &Rgba<u8>| px[3] < VISIBLE_ALPHA && px.0[..3] != [0; 3];
    if !image.pixels().any(hidden) {
        return Cow::Borrowed(image);
    }
    let mut image = image.clone();
    for px in image.pixels_mut().filter(|px| hidden(px)) {
        px.0[..3].fill(0);
    }
    Cow::Owned(image)
}

/// The 64-bit difference hash of an image as it is seen: shrink to 9×8 grey, then one bit per
/// neighbour pair (left brighter than right). Near-identical images differ in few bits.
pub fn dhash(image: &RgbaImage) -> u64 {
    dhash_of_all(&seen(image))
}

/// [`dhash`], then for a frame with colours nobody sees the hash that counts them: hashes stored
/// before `seen` were made like that.
fn frame_dhashes(frame: &RgbaImage) -> impl Iterator<Item = u64> {
    let seen = seen(frame);
    let hidden = matches!(seen, Cow::Owned(_)).then(|| dhash_of_all(frame));
    std::iter::once(dhash_of_all(&seen)).chain(hidden)
}

/// The dHash of every pixel's colour, seen or not.
fn dhash_of_all(image: &RgbaImage) -> u64 {
    let small = image::imageops::resize(image, 9, 8, FilterType::Triangle);
    let grey = DynamicImage::ImageRgba8(small).to_luma8();
    let mut hash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            let left = grey.get_pixel(x, y)[0];
            let right = grey.get_pixel(x + 1, y)[0];
            hash = (hash << 1) | u64::from(left > right);
        }
    }
    hash
}

/// Bits that differ between two dHashes.
pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

mod avif_in;
pub mod avis;
pub mod config;
pub mod encode;
pub mod paint_avif;
mod yuv;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod bench;
