//! Reading AVIF uploads, still and animated (ADR 0095): the container through `zenavif-parse`, the
//! AV1 pictures through `rav1d-safe`, both without unsafe code.
//!
//! What the header says (sides, frames, length) is checked against the limits before any AV1 is
//! decoded. The work is done on a thread of its own: the decoder needs more stack than a server
//! thread may have, and a panic in it ends there, as an error. The two threads take turns, so a
//! file never uses more than one core and never holds more than one finished frame.

use std::borrow::Cow;
use std::sync::mpsc::{Receiver, Sender, channel};

use image::{Delay, Frame, RgbaImage, imageops};
use rav1d_safe::{Decoder, Settings, Strictness};
use zenavif_parse::{
    AV1Metadata, AvifParser, CleanAperture, ColorInformation, DecodeConfig, GridConfig,
    ImageMirror, ImageRotation, Unstoppable,
};

use crate::yuv::{self, Colour};
use crate::{
    Canvas, Format, Limits, MediaError, OnFrame, check_side, invalid, shown_ms, too_long,
    too_many_frames, too_many_pixels, walk,
};

/// The decoding thread's stack: far above what `rav1d-safe` uses, optimised or not.
const STACK: usize = 16 * 1024 * 1024;
/// Tiles in one grid picture.
const MAX_TILES: u32 = 256;
/// What the pictures a decoder holds (references and the one being made) may take together, for
/// the colours and for the alpha. The API's container has 512 MB for everything; with these, the
/// two finished frames of the largest paint (128 MB), the file and what the decoder keeps besides
/// its pictures, a check stays under 330 MB.
///
/// Colours: one 4096 x 4096 still in 10-bit 4:4:4 (97 MB), or nine such pictures of 4096 x 512
/// (eight references and the one being made, 109 MB). Alpha: three of 4096 x 4096 in 8 bits
/// (49 MB); a fourth next to four of the colours would take a check to 343 MB.
const COLOUR_BYTES: u64 = 112 * 1024 * 1024;
const ALPHA_BYTES: u64 = 50 * 1024 * 1024;

const UNREADABLE: MediaError = MediaError::Unsupported(Cow::Borrowed(
    "This AVIF uses a feature that can't be read. Save it as a plain AVIF, WebP or PNG.",
));
const UNREADABLE_ALPHA: MediaError = MediaError::Unsupported(Cow::Borrowed(
    "This AVIF stores its transparency in a way that can't be read. Save it as WebP or PNG.",
));

/// What the decoding thread hands over.
enum Step {
    Canvas {
        width: u32,
        height: u32,
        animated: bool,
    },
    /// A full-canvas frame and how long it shows, in milliseconds.
    Frame(RgbaImage, u32),
    End,
    Fail(MediaError),
}

/// The decoding thread's side: it makes the next frame only when asked.
struct Link {
    asked: Receiver<()>,
    steps: Sender<Step>,
}

impl Link {
    fn wait(&self) -> Result<(), MediaError> {
        self.asked.recv().map_err(|_| MediaError::Cancelled)
    }

    fn send(&self, step: Step) -> Result<(), MediaError> {
        self.steps.send(step).map_err(|_| MediaError::Cancelled)
    }
}

/// Decodes all of an AVIF under `limits`, a frame at a time, as [`crate::decode_frames`] does.
pub(crate) fn decode(
    bytes: &[u8],
    limits: &Limits,
    on_frame: &mut OnFrame<'_>,
) -> Result<(Canvas, u32), MediaError> {
    std::thread::scope(|scope| {
        let (ask, asked) = channel();
        let (steps, made) = channel();
        let worker = std::thread::Builder::new()
            .name("avif".into())
            .stack_size(STACK)
            .spawn_scoped(scope, move || {
                let link = Link { asked, steps };
                let last = match read(bytes, limits, &link) {
                    Ok(()) => Step::End,
                    Err(err) => Step::Fail(err),
                };
                // Nobody listens any more when the caller stopped early.
                let _ = link.send(last);
            })
            .map_err(|err| MediaError::Encode(format!("no thread to decode on: {err}")))?;
        let result = receive(limits, on_frame, &ask, &made);
        // Ends the thread if it still waits; a panic in it was already reported by `receive`.
        drop(ask);
        let _ = worker.join();
        result
    })
}

/// The caller's side of [`decode`].
fn receive(
    limits: &Limits,
    on_frame: &mut OnFrame<'_>,
    ask: &Sender<()>,
    made: &Receiver<Step>,
) -> Result<(Canvas, u32), MediaError> {
    // The thread went away without a word: the decoder panicked.
    let broken = || MediaError::Invalid("the AVIF decoder gave up".into());
    let (width, height, animated) = match made.recv() {
        Ok(Step::Canvas {
            width,
            height,
            animated,
        }) => (width, height, animated),
        Ok(Step::Fail(err)) => return Err(err),
        _ => return Err(broken()),
    };
    let canvas = Canvas {
        format: Format::Avif,
        width,
        height,
    };
    let mut frames = std::iter::from_fn(|| {
        // A thread that is gone shows in `recv`.
        let _ = ask.send(());
        match made.recv() {
            Ok(Step::Frame(image, delay)) => Some(Ok((image, delay))),
            Ok(Step::End) => None,
            Ok(Step::Fail(err)) => Some(Err(err)),
            _ => Some(Err(broken())),
        }
    });
    let count = if animated {
        walk(
            frames.map(|frame| {
                frame.map(|(image, delay)| {
                    Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(delay, 1))
                })
            }),
            &canvas,
            limits,
            on_frame,
        )?
    } else {
        let (image, _) = frames.next().ok_or_else(broken)??;
        on_frame(&canvas, image, 0)?;
        1
    };
    Ok((canvas, count))
}

/// The whole file, on the decoding thread.
fn read(bytes: &[u8], limits: &Limits, link: &Link) -> Result<(), MediaError> {
    let has_still = check_tables(bytes, limits)?;
    // The parser takes only the two AVIF main brands; `sniff` lets a few more through.
    let major = bytes.get(8..12).unwrap_or_default();
    let file = if matches!(major, b"avif" | b"avis") {
        Cow::Borrowed(bytes)
    } else {
        let mut copy = bytes.to_vec();
        if let Some(brand) = copy.get_mut(8..12) {
            brand.copy_from_slice(b"avif");
        }
        Cow::Owned(copy)
    };
    let parser = parse(&file, limits)?;
    // A file can hold both a still and an animation. Browsers go by the main brand, and take the
    // animation when it says neither.
    if parser.animation_info().is_some() && !(has_still && major == b"avif") {
        animation(&parser, limits, link)
    } else {
        still(&file, &parser, limits, link)
    }
}

fn parse<'a>(bytes: &'a [u8], limits: &Limits) -> Result<AvifParser<'a>, MediaError> {
    // The sides are checked here, in our own words.
    let config = DecodeConfig::unlimited()
        .with_peak_memory_limit(64 * 1024 * 1024)
        .with_max_animation_frames(limits.max_frames)
        .with_max_grid_tiles(MAX_TILES);
    AvifParser::from_bytes_with_config(bytes, &config, &Unstoppable)
        .map_err(|err| parse_error(err.error()))
}

fn parse_error(err: &zenavif_parse::Error) -> MediaError {
    match err {
        zenavif_parse::Error::Unsupported(_) => UNREADABLE,
        zenavif_parse::Error::ResourceLimitExceeded(what) => {
            MediaError::TooLarge(format!("The AVIF is too large to process: {what}."))
        }
        err => invalid(err),
    }
}

/// Checks the picture's size, as stored and as shown, and returns the latter.
fn check_size(size: (u32, u32), turns: &[Turn], limits: &Limits) -> Result<(u32, u32), MediaError> {
    check_side(size.0, size.1, &sides_only(limits))?;
    let (width, height) = turns.iter().fold(size, |size, turn| turn.size(size));
    check_side(width, height, limits)?;
    Ok((width, height))
}

/// The limits for what is decoded: the shape rules are about what is shown.
fn sides_only(limits: &Limits) -> Limits {
    Limits {
        max_aspect: None,
        max_tall: None,
        ..*limits
    }
}

fn animation(parser: &AvifParser<'_>, limits: &Limits, link: &Link) -> Result<(), MediaError> {
    let info = parser.animation_info().ok_or_else(|| missing("frames"))?;
    let size = parser
        .animation_dimensions()
        .ok_or_else(|| missing("size"))?;
    let turns = [Turn {
        crop: info.spatial.clean_aperture,
        rotation: info.spatial.rotation,
        mirror: info.spatial.mirror,
    }];
    let (width, height) = check_size(size, &turns, limits)?;
    let count = info.frame_count;
    if count == 0 {
        return Err(MediaError::Invalid("the animation has no frames".into()));
    }
    if count > limits.max_frames as usize {
        return Err(too_many_frames(limits));
    }
    if count as u64 * u64::from(size.0) * u64::from(size.1) > limits.max_total_pixels {
        return Err(too_many_pixels(limits));
    }

    // Every frame's place, length and headers, before the first is decoded.
    let mut delays = Vec::with_capacity(count);
    let mut duration: u64 = 0;
    let (mut colour_work, mut alpha_work) = (Work::new(count), Work::new(count));
    for index in 0..count {
        let delay = delay_ms(parser, index)?;
        duration += u64::from(shown_ms(delay));
        if duration > limits.max_duration_ms {
            return Err(too_long(limits));
        }
        delays.push(delay);
        let sample = parser
            .frame(index)
            .map_err(|err| parse_error(err.error()))?;
        colour_work.add(&sample.data)?;
        match &sample.alpha_data {
            Some(alpha) => alpha_work.add(alpha)?,
            // The alpha track ends early: broken, not opaque from here on.
            None if info.has_alpha => return Err(broken_frame(index, count)),
            None => {}
        }
    }
    link.send(Step::Canvas {
        width,
        height,
        animated: true,
    })?;

    let stated = stated(parser.animation_nclx_color_info());
    let premultiplied = parser.animation_premultiplied_alpha().unwrap_or(false);
    let mut colour = open_decoder(size, Layers::default(), COLOUR_BYTES)?;
    let mut alpha = if info.has_alpha {
        Some(open_decoder(size, Layers::default(), ALPHA_BYTES)?)
    } else {
        None
    };
    for (index, delay) in delays.into_iter().enumerate() {
        link.wait()?;
        let sample = parser
            .frame(index)
            .map_err(|err| parse_error(err.error()))?;
        let broken = || broken_frame(index, count);
        let picture = next_picture(&mut colour, &sample.data, size, broken)?;
        let mask = match (&mut alpha, &sample.alpha_data) {
            (Some(decoder), Some(data)) => Some(next_picture(decoder, data, size, broken)?),
            _ => None,
        };
        let image = yuv::to_rgba(&picture, mask.as_ref(), stated, premultiplied)?;
        link.send(Step::Frame(turned(image, &turns), delay))?;
    }
    link.wait()
}

/// How long a frame shows: from its rounded start to its rounded end, so the rounding never adds
/// up over a long animation.
fn delay_ms(parser: &AvifParser<'_>, index: usize) -> Result<u32, MediaError> {
    let timing = parser
        .frame_timing(index)
        .map_err(|err| parse_error(err.error()))?;
    let scale = u128::from(timing.timescale);
    let ms = |ticks: u128| (ticks * 1000 + scale / 2).checked_div(scale);
    let start = u128::from(timing.pts_in_timescales);
    let end = start + u128::from(timing.duration_in_timescales);
    match (ms(start), ms(end)) {
        (Some(start), Some(end)) => Ok(u32::try_from(end - start).unwrap_or(u32::MAX)),
        _ => Err(MediaError::Invalid("the animation has no clock".into())),
    }
}

fn still(
    bytes: &[u8],
    parser: &AvifParser<'_>,
    limits: &Limits,
    link: &Link,
) -> Result<(), MediaError> {
    // Pictures laid over each other. Chromium shows them, but hardly any encoder writes them.
    if parser.is_overlay() {
        return Err(UNREADABLE);
    }
    let mut turns: Vec<Turn> = parser
        .pre_transforms()
        .iter()
        .map(|t| Turn {
            crop: t.clean_aperture,
            rotation: t.rotation,
            mirror: t.mirror,
        })
        .collect();
    turns.push(Turn {
        crop: parser.clean_aperture().copied(),
        rotation: parser.rotation().copied(),
        mirror: parser.mirror().copied(),
    });
    let grid = parser.grid_config();
    let size = match (grid, parser.spatial_extents()) {
        (Some(g), _) if g.output_width > 0 && g.output_height > 0 => {
            (g.output_width, g.output_height)
        }
        (_, Some(size)) => (size.width, size.height),
        _ => return Err(missing("size")),
    };
    let (width, height) = check_size(size, &turns, limits)?;
    link.send(Step::Canvas {
        width,
        height,
        animated: false,
    })?;
    link.wait()?;

    let stated = stated(parser.nclx_color_info());
    let image = if let Some(grid) = grid {
        grid_picture(bytes, parser, grid, size, stated, limits)?
    } else {
        let layers = Layers {
            point: parser.operating_point().map_or(0, |p| p.op_index),
            layer: parser.layer_selector().map(|l| l.layer_id),
        };
        let data = parser
            .primary_data()
            .map_err(|err| parse_error(err.error()))?;
        let picture = single_picture(&data, size, layers, COLOUR_BYTES)?;
        let mask = match parser.alpha_data() {
            Some(data) => {
                let data = data.map_err(|err| parse_error(err.error()))?;
                Some(single_picture(&data, size, Layers::default(), ALPHA_BYTES)?)
            }
            None => None,
        };
        yuv::to_rgba(
            &picture,
            mask.as_ref(),
            stated,
            parser.premultiplied_alpha(),
        )?
    };
    link.send(Step::Frame(turned(image, &turns), 0))?;
    link.wait()
}

/// A picture cut into equal tiles, row by row. The last column and row may stick out.
fn grid_picture(
    bytes: &[u8],
    parser: &AvifParser<'_>,
    grid: &GridConfig,
    (width, height): (u32, u32),
    stated: Option<Colour>,
    limits: &Limits,
) -> Result<RgbaImage, MediaError> {
    let (columns, rows) = (u32::from(grid.columns), u32::from(grid.rows));
    let count = u32::try_from(parser.grid_tile_count()).unwrap_or(u32::MAX);
    if count == 0 || count != columns * rows {
        return Err(MediaError::Invalid("a tile is missing".into()));
    }
    // Its alpha is a grid of the same shape, which the parser finds but doesn't open.
    let mask_file = if parser.alpha_data().is_some() {
        Some(alpha_grid_file(bytes, parser, limits)?)
    } else if parser.has_alpha_aux_items() {
        return Err(UNREADABLE_ALPHA);
    } else {
        None
    };
    let mask = match &mask_file {
        Some(file) => Some(parse(file, limits)?),
        None => None,
    };
    let tile_data = |file: &AvifParser<'_>, index: u32| -> Result<Vec<u8>, MediaError> {
        file.tile_data(index as usize)
            .map(Cow::into_owned)
            .map_err(|err| parse_error(err.error()))
    };

    let header = AV1Metadata::parse_av1_bitstream(&tile_data(parser, 0)?)
        .map_err(|err| parse_error(err.error()))?;
    let tile = (header.max_frame_width.get(), header.max_frame_height.get());
    // The tiles cover the picture, with no row or column to spare. One of them may still be far
    // bigger than what is shown of it.
    let fits = |tile: u32, n: u32, side: u32| {
        let (tile, n, side) = (u64::from(tile), u64::from(n), u64::from(side));
        tile * n >= side && tile * (n - 1) < side
    };
    if !fits(tile.0, columns, width) || !fits(tile.1, rows, height) {
        return Err(MediaError::Invalid(
            "the tiles don't fit the picture".into(),
        ));
    }
    let mut tile_limits = sides_only(limits);
    tile_limits.max_side = limits.max_side.max(1024);
    check_side(tile.0, tile.1, &tile_limits)?;

    let mut out = RgbaImage::new(width, height);
    for index in 0..count {
        let layers = Layers {
            point: parser
                .tile_operating_point(index as usize)
                .map_or(0, |p| p.op_index),
            layer: parser
                .tile_layer_selector(index as usize)
                .map(|l| l.layer_id),
        };
        let picture = single_picture(&tile_data(parser, index)?, tile, layers, COLOUR_BYTES)?;
        let alpha = match &mask {
            Some(mask) => Some(single_picture(
                &tile_data(mask, index)?,
                tile,
                Layers::default(),
                ALPHA_BYTES,
            )?),
            None => None,
        };
        let image = yuv::to_rgba(
            &picture,
            alpha.as_ref(),
            stated,
            parser.premultiplied_alpha(),
        )?;
        // `replace` cuts off what sticks out.
        let x = i64::from(index % columns) * i64::from(tile.0);
        let y = i64::from(index / columns) * i64::from(tile.1);
        imageops::replace(&mut out, &image, x, y);
    }
    Ok(out)
}

/// A copy of the file whose main picture is the alpha grid of `parser`'s, so that its tiles can be
/// read like any other grid's.
fn alpha_grid_file(
    bytes: &[u8],
    parser: &AvifParser<'_>,
    limits: &Limits,
) -> Result<Vec<u8>, MediaError> {
    let Some(Ok(descriptor)) = parser.alpha_data() else {
        return Err(UNREADABLE_ALPHA);
    };
    let (at, wide, items) = helpers_of_primary(bytes).ok_or(UNREADABLE_ALPHA)?;
    let mut found = None;
    // Two at most in a real file: alpha and depth.
    for item in items.into_iter().take(4) {
        let mut copy = bytes.to_vec();
        let id = item.to_be_bytes();
        let id = if wide { &id[..] } else { &id[2..] };
        copy.get_mut(at..at + id.len())
            .ok_or(UNREADABLE_ALPHA)?
            .copy_from_slice(id);
        let same = parse(&copy, limits).is_ok_and(|mask| {
            mask.grid_config().is_some()
                && mask.grid_config() == parser.grid_config()
                && mask.grid_tile_count() == parser.grid_tile_count()
                && mask.primary_data().is_ok_and(|data| data == descriptor)
        });
        // Two that look the same can't be told apart: don't guess.
        if same && found.replace(copy).is_some() {
            return Err(UNREADABLE_ALPHA);
        }
    }
    found.ok_or(UNREADABLE_ALPHA)
}

/// Which of a picture's layers to show.
#[derive(Clone, Copy, Default)]
struct Layers {
    /// The AV1 operating point.
    point: u8,
    /// One layer by number; `None` or 0xffff for the best one.
    layer: Option<u16>,
}

impl Layers {
    /// The one layer asked for, if there is one.
    fn chosen(self) -> Option<u16> {
        self.layer.filter(|&layer| layer != 0xffff)
    }
}

fn open_decoder(
    (width, height): (u32, u32),
    layers: Layers,
    max_bytes: u64,
) -> Result<Decoder, MediaError> {
    // Room for eight references and a few more pictures at 16 bits and full colour, with borders.
    let picture = (u64::from(width) + 256) * (u64::from(height) + 256) * 6;
    let mut settings = Settings::default();
    // One thread: the API and the worker run as many files side by side as there are cores.
    settings.threads = 1;
    settings.max_frame_delay = 1;
    settings.apply_grain = true;
    settings.strictness = Strictness::Strict;
    // The stream can't make a picture bigger than the container says.
    settings.frame_size_limit = width.saturating_mul(height);
    settings.max_picture_bytes = usize::try_from((picture * 11).min(max_bytes)).ok();
    settings.operating_point = layers.point;
    settings.all_layers = layers.chosen().is_some();
    Decoder::with_settings(settings).map_err(|err| invalid(err.error()))
}

/// The one picture of a still item (or of a tile).
fn single_picture(
    data: &[u8],
    size: (u32, u32),
    layers: Layers,
    max_bytes: u64,
) -> Result<rav1d_safe::Frame, MediaError> {
    Work::new(1).add(data)?;
    let mut decoder = open_decoder(size, layers, max_bytes)?;
    let mut picture = decoder
        .decode(data)
        .map_err(|err| decode_error(err.error(), None))?;
    if picture.is_none() {
        // A picture with fewer layers than announced comes out only at the end.
        decoder.end_input();
        picture = decoder
            .get_frame()
            .map_err(|err| decode_error(err.error(), None))?;
    }
    for _ in 0..layers.chosen().unwrap_or(0) {
        if picture.is_none() {
            break;
        }
        picture = decoder
            .get_frame()
            .map_err(|err| decode_error(err.error(), None))?;
    }
    let picture = picture.ok_or_else(|| missing("picture"))?;
    right_size(picture, size)
}

/// The next picture of a track: exactly one for each of its samples.
fn next_picture(
    decoder: &mut Decoder,
    data: &[u8],
    size: (u32, u32),
    broken: impl Fn() -> MediaError,
) -> Result<rav1d_safe::Frame, MediaError> {
    let picture = decoder
        .decode(data)
        .map_err(|err| decode_error(err.error(), Some(broken())))?
        .ok_or_else(&broken)?;
    let more = decoder
        .get_frame()
        .map_err(|err| decode_error(err.error(), Some(broken())))?;
    if more.is_some() {
        return Err(broken());
    }
    right_size(picture, size)
}

/// `broken` is what a damaged stream is reported as, if not in the decoder's own words.
fn decode_error(err: &rav1d_safe::Error, broken: Option<MediaError>) -> MediaError {
    match err {
        // The decoder's words for [`COLOUR_BYTES`] and [`ALPHA_BYTES`].
        rav1d_safe::Error::Other(why) if why.contains("storage limit") => MediaError::TooLarge(
            "This AVIF needs too much memory to process. Make it smaller, or save it as WebP."
                .into(),
        ),
        err => broken.unwrap_or_else(|| invalid(err)),
    }
}

fn right_size(
    picture: rav1d_safe::Frame,
    size: (u32, u32),
) -> Result<rav1d_safe::Frame, MediaError> {
    if (picture.width(), picture.height()) == size {
        Ok(picture)
    } else {
        Err(MediaError::Invalid(
            "a picture isn't the size the file says".into(),
        ))
    }
}

fn missing(what: &str) -> MediaError {
    MediaError::Invalid(format!("the AVIF has no {what}"))
}

fn broken_frame(index: usize, count: usize) -> MediaError {
    MediaError::Invalid(format!("frame {} of {count} is broken", index + 1))
}

/// The work a stream asks for, read from its block headers. A few bytes can hold a whole hidden
/// picture, so the pictures shown say nothing about the pictures decoded.
struct Work {
    /// Coded pictures left: one hidden and one shown for each frame, and some to spare.
    pictures: usize,
    blocks: usize,
}

impl Work {
    fn new(frames: usize) -> Self {
        Self {
            pictures: frames * 2 + 8,
            blocks: frames * 256 + 1024,
        }
    }

    fn add(&mut self, data: &[u8]) -> Result<(), MediaError> {
        let short = || MediaError::Invalid("a picture is cut short".into());
        let too_much = || MediaError::Invalid("the AVIF hides too many pictures".into());
        if data.is_empty() {
            return Err(short());
        }
        let mut pos = 0;
        while let Some(&head) = data.get(pos) {
            self.blocks = self.blocks.checked_sub(1).ok_or_else(too_much)?;
            // A frame header, or a whole frame.
            if matches!((head >> 3) & 15, 3 | 6) {
                self.pictures = self.pictures.checked_sub(1).ok_or_else(too_much)?;
            }
            pos += 1 + usize::from(head & 4 != 0);
            if head & 2 == 0 {
                // No length: it goes to the end.
                break;
            }
            let mut size: u64 = 0;
            for i in 0..8 {
                let byte = *data.get(pos).ok_or_else(short)?;
                pos += 1;
                size |= u64::from(byte & 0x7f) << (i * 7);
                if byte & 0x80 == 0 {
                    break;
                }
            }
            pos = usize::try_from(size)
                .ok()
                .and_then(|size| pos.checked_add(size))
                .filter(|&end| end <= data.len())
                .ok_or_else(short)?;
        }
        Ok(())
    }
}

/// The container's own colours, if it states them as codes.
fn stated(info: Option<&ColorInformation>) -> Option<Colour> {
    match info {
        Some(&ColorInformation::Nclx {
            color_primaries,
            transfer_characteristics,
            matrix_coefficients,
            full_range,
        }) => Some(Colour {
            primaries: color_primaries,
            transfer: transfer_characteristics,
            matrix: matrix_coefficients,
            full_range,
        }),
        _ => None,
    }
}

/// What is done to a decoded picture before it is shown: cut, then rotated, then mirrored (the
/// order the format sets).
#[derive(Clone, Copy, Default)]
struct Turn {
    crop: Option<CleanAperture>,
    rotation: Option<ImageRotation>,
    mirror: Option<ImageMirror>,
}

impl Turn {
    /// The rectangle `crop` keeps (x, y, width, height). One that isn't whole pixels inside the
    /// picture is ignored. Chromium ignores all of them; cut here, so that nothing the author
    /// removed comes back.
    fn rect(&self, (width, height): (u32, u32)) -> Option<(u32, u32, u32, u32)> {
        let c = self.crop?;
        let side = |full: u32, n: u32, d: u32, off_n: i32, off_d: u32| {
            if d == 0 || off_d == 0 || n == 0 || !n.is_multiple_of(d) {
                return None;
            }
            let size = n / d;
            // The offset is between the two centres.
            let spare = i128::from(full) - i128::from(size);
            let twice = 2 * i128::from(off_n) + spare * i128::from(off_d);
            let unit = 2 * i128::from(off_d);
            if twice % unit != 0 || !(0..=spare).contains(&(twice / unit)) {
                return None;
            }
            Some((u32::try_from(twice / unit).ok()?, size))
        };
        let (x, w) = side(width, c.width_n, c.width_d, c.horiz_off_n, c.horiz_off_d)?;
        let (y, h) = side(height, c.height_n, c.height_d, c.vert_off_n, c.vert_off_d)?;
        Some((x, y, w, h))
    }

    fn size(&self, size: (u32, u32)) -> (u32, u32) {
        let (w, h) = self.rect(size).map_or(size, |(_, _, w, h)| (w, h));
        match self.rotation.map(|r| r.angle) {
            Some(90 | 270) => (h, w),
            _ => (w, h),
        }
    }

    fn apply(&self, mut image: RgbaImage) -> RgbaImage {
        let full = image.dimensions();
        if let Some((x, y, w, h)) = self.rect(full)
            && (w, h) != full
        {
            image = imageops::crop_imm(&image, x, y, w, h).to_image();
        }
        // The file counts anticlockwise, `image` clockwise.
        match self.rotation.map(|r| r.angle) {
            Some(90) => image = imageops::rotate270(&image),
            Some(180) => imageops::rotate180_in_place(&mut image),
            Some(270) => image = imageops::rotate90(&image),
            _ => {}
        }
        match self.mirror.map(|m| m.axis) {
            Some(0) => imageops::flip_vertical_in_place(&mut image),
            Some(_) => imageops::flip_horizontal_in_place(&mut image),
            None => {}
        }
        image
    }
}

fn turned(image: RgbaImage, turns: &[Turn]) -> RgbaImage {
    turns.iter().fold(image, |image, turn| turn.apply(image))
}

/// The boxes in `bytes`: each its type, where its content starts, and its content. Stops at the
/// first that makes no sense; the parser says what is wrong with it.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = (&[u8], usize, &[u8])> {
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        let kind = bytes.get(pos + 4..pos + 8)?;
        let (start, end) = extent(bytes, pos)?;
        pos = end;
        Some((kind, start, bytes.get(start..end)?))
    })
}

/// Where the content of the box at `pos` starts and ends.
fn extent(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    let (header, size) = match be(bytes.get(pos..pos + 4)?) {
        // To the end of the file.
        0 => (8, u64::MAX),
        1 => (16, be(bytes.get(pos + 8..pos + 16)?)),
        size => (8, size),
    };
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    let end = pos.saturating_add(size).min(bytes.len());
    (size >= header && pos + header <= end).then_some((pos + header, end))
}

/// A big-endian number of up to eight bytes.
fn be(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, &b| (n << 8) | u64::from(b))
}

/// What the tables in a file add up to, in bytes. The parser copies them and compares them with
/// each other, so a small file with odd tables could keep it busy for minutes or fill the memory.
#[derive(Default)]
struct Tables {
    references: usize,
    items: usize,
    places: usize,
    properties: usize,
    links: usize,
    /// How many tracks have samples.
    tracks: usize,
}

impl Tables {
    /// Adds the tables anywhere in `region`. Not box by box: the parser goes on reading where a
    /// table's last row ends, so one can hide in the padding of another. Checked as they add up:
    /// tables may overlap, and reading each to its end would take the square of the file's size.
    fn scan(&mut self, region: &[u8], file: usize, limits: &Limits) -> Result<(), MediaError> {
        for (at, kind) in region.windows(4).enumerate().skip(4) {
            if !matches!(kind[0], b'i' | b's' | b'c') {
                continue;
            }
            let content = || {
                extent(region, at - 4)
                    .and_then(|(start, end)| region.get(start..end))
                    .unwrap_or_default()
            };
            // The rows of a sample table, after `skip` bytes of its content.
            let rows = |skip: usize| {
                let rows = be(content().get(skip..skip + 4).unwrap_or_default());
                if rows > u64::from(limits.max_frames) {
                    Err(too_many_frames(limits))
                } else {
                    Ok(())
                }
            };
            match kind {
                b"iref" => self.references += content().len(),
                b"iinf" => self.items += content().len(),
                b"ipco" => self.properties += content().len(),
                b"ipma" => self.links += content().len(),
                b"iloc" => {
                    self.places += content().len();
                    self.check()?;
                    if !items_fit(content(), file) {
                        return Err(odd_tables());
                    }
                }
                // Pictures laid over each other aren't read (see `still`), and the parser would
                // copy the properties of every one of them.
                b"iovl" => return Err(UNREADABLE),
                b"stbl" => self.tracks += 1,
                b"stsz" => rows(8)?,
                b"stts" | b"stsc" | b"stco" | b"co64" | b"stss" => rows(4)?,
                _ => {}
            }
        }
        self.check()
    }

    /// Far above what 256 tiles with alpha need. Each link copies its property, and one of those
    /// can be a large colour profile.
    fn check(&self) -> Result<(), MediaError> {
        let copies = self.properties.saturating_add(self.links);
        if self.references > 16 * 1024
            || self.links > 16 * 1024
            || self.items > 64 * 1024
            || self.places > 64 * 1024
            || self.tracks > 16
            || copies.saturating_mul(self.links) > 256 * 1024 * 1024
        {
            return Err(odd_tables());
        }
        Ok(())
    }
}

fn odd_tables() -> MediaError {
    MediaError::Invalid("the AVIF's tables don't add up".into())
}

/// Checks the file's tables before the parser reads them. Returns whether it has a still picture.
fn check_tables(bytes: &[u8], limits: &Limits) -> Result<bool, MediaError> {
    let mut tables = Tables::default();
    let mut has_still = false;
    for (kind, start, content) in boxes(bytes) {
        match kind {
            b"meta" => {
                has_still = true;
                let mut from = 4;
                // All but `idat`, which holds pictures.
                for (kind, at, inner) in boxes(content.get(4..).unwrap_or_default()) {
                    let end = 4 + at + inner.len();
                    if kind != b"idat" {
                        let region = content.get(from..end).unwrap_or_default();
                        tables.scan(region, bytes.len(), limits)?;
                    }
                    from = end;
                }
            }
            b"moov" => {
                let region = bytes.get(start - 8..start + content.len());
                tables.scan(region.unwrap_or_default(), bytes.len(), limits)?;
            }
            _ => {}
        }
    }
    Ok(has_still)
}

/// Whether no item in an `iloc` box is longer than the file: its pieces may overlap, and are put
/// together in memory. Items inside other items aren't taken. A box that is cut short is the
/// parser's to refuse.
fn items_fit(mut content: &[u8], file: usize) -> bool {
    fn take(content: &mut &[u8], n: u64) -> Option<u64> {
        let (value, rest) = content.split_at_checked(usize::try_from(n).ok()?)?;
        *content = rest;
        Some(be(value))
    }
    let file = file as u64;
    let c = &mut content;
    let mut check = || -> Option<bool> {
        let version = take(c, 4)? >> 24;
        let sizes = take(c, 2)?;
        let (offset, length) = (sizes >> 12 & 15, sizes >> 8 & 15);
        let (base, index) = (sizes >> 4 & 15, sizes & 15);
        let wide = if version < 2 { 2 } else { 4 };
        for _ in 0..take(c, wide)? {
            take(c, wide)?;
            if version > 0 && take(c, 2)? & 15 > 1 {
                return Some(false);
            }
            take(c, 2)?;
            take(c, base)?;
            let pieces = take(c, 2)?;
            let mut total: u64 = 0;
            for _ in 0..pieces {
                if version > 0 {
                    take(c, index)?;
                }
                take(c, offset)?;
                // No length means all there is.
                let len = match take(c, length)? {
                    0 => file,
                    len => len,
                };
                total = total.saturating_add(len);
            }
            if pieces > 1 && total > file {
                return Some(false);
            }
        }
        Some(true)
    };
    check().unwrap_or(true)
}

/// Where the main picture's number is in the file, whether it takes four bytes (else two), and the
/// items that belong to it (`auxl`: alpha, depth).
fn helpers_of_primary(bytes: &[u8]) -> Option<(usize, bool, Vec<u32>)> {
    let (_, start, content) = boxes(bytes).find(|(kind, ..)| *kind == b"meta")?;
    let content = content.get(4..)?;
    let (_, at, pitm) = boxes(content).find(|(kind, ..)| *kind == b"pitm")?;
    let wide = *pitm.first()? > 0;
    let primary = be(pitm.get(4..if wide { 8 } else { 6 })?);
    let mut items = Vec::new();
    for (_, _, iref) in boxes(content).filter(|(kind, ..)| *kind == b"iref") {
        let id = if *iref.first()? > 0 { 4 } else { 2 };
        for (_, _, link) in boxes(iref.get(4..)?).filter(|(kind, ..)| *kind == b"auxl") {
            let from = be(link.get(..id)?);
            let mut to = link.get(id + 2..)?.chunks_exact(id);
            if to.any(|to| be(to) == primary) {
                items.push(u32::try_from(from).ok()?);
            }
        }
    }
    Some((start + 4 + at + 4, wide, items))
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::avis::AvisEncoder;
    use crate::{decode_frames, probe};

    const ALPHA: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";

    const RED: Rgba<u8> = Rgba([230, 20, 20, 255]);
    const BLUE: Rgba<u8> = Rgba([20, 20, 230, 255]);

    /// Red at the left, blue at the right; the bottom half see-through when `see_through`.
    fn halves(w: u32, h: u32, see_through: bool) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let mut px = if x < w / 2 { RED } else { BLUE };
            if see_through && y >= h / 2 {
                px[3] = 0;
            }
            px
        })
    }

    fn still_file(image: &RgbaImage) -> Vec<u8> {
        let pixels: Vec<ravif::RGBA8> = image
            .pixels()
            .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
            .collect();
        let (w, h) = image.dimensions();
        ravif::Encoder::new()
            .with_quality(95.0)
            .with_alpha_quality(95.0)
            .with_speed(10)
            .encode_rgba(ravif::Img::new(&pixels[..], w as usize, h as usize))
            .unwrap()
            .avif_file
    }

    /// A square that moves, on a see-through ground.
    fn moving(w: u32, h: u32, step: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            if (step * 4..step * 4 + 24).contains(&x) && (8..32).contains(&y) {
                RED
            } else {
                Rgba([20, 20, 230, 0])
            }
        })
    }

    const DELAYS: [u32; 6] = [40, 200, 30, 500, 120, 60];

    fn moving_file() -> Vec<u8> {
        let mut encoder = AvisEncoder::new(64, 48, 95.0, 10).unwrap();
        for (step, delay) in (0..).zip(DELAYS) {
            encoder.add_frame(&moving(64, 48, step), delay).unwrap();
        }
        encoder.finish(None).unwrap().bytes
    }

    type Frames = Vec<(RgbaImage, u32)>;

    fn frames_of(bytes: &[u8], limits: &Limits) -> Result<Frames, MediaError> {
        let mut out = Vec::new();
        let (canvas, count) = decode_frames(bytes, limits, &mut |canvas, image, delay| {
            assert_eq!(image.dimensions(), (canvas.width, canvas.height));
            out.push((image, delay));
            Ok(())
        })?;
        assert_eq!(canvas.format, Format::Avif);
        assert_eq!(count as usize, out.len());
        Ok(out)
    }

    fn limits() -> Limits {
        Limits::builtin_default()
    }

    fn near(got: Rgba<u8>, want: Rgba<u8>) -> bool {
        // The colour under a see-through pixel doesn't count.
        got[3].abs_diff(want[3]) < 16
            && (want[3] == 0 || (0..3).all(|i| got[i].abs_diff(want[i]) < 24))
    }

    #[track_caller]
    fn assert_near(image: &RgbaImage, at: (u32, u32), want: Rgba<u8>) {
        let got = *image.get_pixel(at.0, at.1);
        assert!(near(got, want), "{at:?}: {got:?} for {want:?}");
    }

    fn bx(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut out = (content.len() as u32 + 8).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(content);
        out
    }

    fn full(kind: &[u8; 4], version: u8, content: &[u8]) -> Vec<u8> {
        bx(kind, &[&[version, 0, 0, 0], content].concat())
    }

    struct Item {
        kind: &'static [u8; 4],
        data: Vec<u8>,
        props: Vec<Vec<u8>>,
        /// References from this item: their type and the item numbers (from 1).
        links: Vec<(&'static [u8; 4], Vec<u16>)>,
    }

    /// A still AVIF of `items`, the first being the main picture.
    fn file_of(items: &[Item]) -> Vec<u8> {
        let ftyp = bx(b"ftyp", b"avif\0\0\0\0avifmif1miaf");
        let meta = |base: u32| {
            let n = items.len() as u16;
            let mut iloc = vec![0x44, 0];
            let mut iinf = n.to_be_bytes().to_vec();
            let (mut iref, mut ipco) = (Vec::new(), Vec::new());
            let mut ipma = u32::from(n).to_be_bytes().to_vec();
            iloc.extend(n.to_be_bytes());
            let (mut at, mut prop) = (base, 0u8);
            for (item, id) in items.iter().zip(1u16..) {
                let len = item.data.len() as u32;
                let id = id.to_be_bytes();
                iloc.extend([&id[..], &[0, 0, 0, 1]].concat());
                iloc.extend(at.to_be_bytes());
                iloc.extend(len.to_be_bytes());
                at += len;
                iinf.extend(full(
                    b"infe",
                    2,
                    &[&id[..], &[0, 0], item.kind, &[0]].concat(),
                ));
                for (kind, to) in &item.links {
                    let mut link = [id, (to.len() as u16).to_be_bytes()].concat();
                    link.extend(to.iter().flat_map(|to| to.to_be_bytes()));
                    iref.extend(bx(kind, &link));
                }
                ipma.extend(id);
                ipma.push(item.props.len() as u8);
                for p in &item.props {
                    ipco.extend(p);
                    prop += 1;
                    ipma.push(prop);
                }
            }
            let iprp = [bx(b"ipco", &ipco), full(b"ipma", 0, &ipma)].concat();
            let hdlr = [&[0; 4][..], b"pict", &[0; 13]].concat();
            full(
                b"meta",
                0,
                &[
                    full(b"hdlr", 0, &hdlr),
                    full(b"pitm", 0, &[0, 1]),
                    full(b"iloc", 0, &iloc),
                    full(b"iinf", 0, &iinf),
                    full(b"iref", 0, &iref),
                    bx(b"iprp", &iprp),
                ]
                .concat(),
            )
        };
        let base = ftyp.len() + meta(0).len() + 8;
        let data: Vec<u8> = items.iter().flat_map(|i| i.data.clone()).collect();
        [ftyp, meta(base as u32), bx(b"mdat", &data)].concat()
    }

    fn ispe(w: u32, h: u32) -> Vec<u8> {
        full(b"ispe", 0, &[w.to_be_bytes(), h.to_be_bytes()].concat())
    }

    fn av1c() -> Vec<u8> {
        bx(b"av1C", &[0x81, 0x20, 0, 0])
    }

    /// The AV1 streams (colour, alpha) of a still file.
    fn streams(image: &RgbaImage) -> (Vec<u8>, Vec<u8>) {
        let file = still_file(image);
        let parser = AvifParser::from_bytes(&file).unwrap();
        (
            parser.primary_data().unwrap().into_owned(),
            parser.alpha_data().unwrap().unwrap().into_owned(),
        )
    }

    /// One 64×48 picture (red, blue; the bottom see-through) with more properties.
    fn with_props(more: &[Vec<u8>]) -> Vec<u8> {
        let (colour, alpha) = streams(&halves(64, 48, true));
        let mut props = vec![ispe(64, 48), av1c()];
        props.extend_from_slice(more);
        file_of(&[
            Item {
                kind: b"av01",
                data: colour,
                props,
                links: vec![],
            },
            Item {
                kind: b"av01",
                data: alpha,
                props: vec![ispe(64, 48), av1c(), full(b"auxC", 0, ALPHA)],
                links: vec![(b"auxl", vec![1])],
            },
        ])
    }

    /// 100×64 out of two 64×64 tiles, with a grid of alpha.
    fn grid_file(alpha_links: bool) -> Vec<u8> {
        let whole = halves(100, 64, true);
        let tile = |x: u32| {
            streams(&RgbaImage::from_fn(64, 64, |tx, ty| {
                *whole.get_pixel((x + tx).min(99), ty)
            }))
        };
        let ((c0, a0), (c1, a1)) = (tile(0), tile(64));
        let layout = vec![0, 0, 0, 1, 0, 100, 0, 64];
        let picture = |data| Item {
            kind: b"av01",
            data,
            props: vec![ispe(64, 64), av1c()],
            links: vec![],
        };
        file_of(&[
            Item {
                kind: b"grid",
                data: layout.clone(),
                props: vec![ispe(100, 64)],
                links: vec![(b"dimg", vec![3, 4])],
            },
            Item {
                kind: b"grid",
                data: layout,
                props: vec![ispe(100, 64), full(b"auxC", 0, ALPHA)],
                links: if alpha_links {
                    vec![(b"auxl", vec![1]), (b"dimg", vec![5, 6])]
                } else {
                    vec![(b"dimg", vec![5, 6])]
                },
            },
            picture(c0),
            picture(c1),
            picture(a0),
            picture(a1),
        ])
    }

    #[test]
    fn a_still_with_alpha_is_read() {
        let image = halves(65, 47, true);
        let frames = frames_of(&still_file(&image), &limits()).unwrap();
        let [(got, 0)] = &frames[..] else {
            panic!("one frame without a delay")
        };
        assert_eq!(got.dimensions(), (65, 47));
        for at in [(5, 5), (60, 5), (5, 40), (60, 40)] {
            assert_near(got, at, *image.get_pixel(at.0, at.1));
        }
    }

    #[test]
    fn an_animation_keeps_its_frames_delays_and_alpha() {
        let file = moving_file();
        let frames = frames_of(&file, &limits()).unwrap();
        assert_eq!(frames.iter().map(|f| f.1).collect::<Vec<_>>(), DELAYS);
        for (step, (got, _)) in (0..).zip(&frames) {
            assert_near(got, (step * 4 + 12, 20), RED);
            assert_near(got, (60, 44), Rgba([0; 4]));
        }
        let p = probe(&file, &limits()).unwrap();
        assert_eq!((p.frames, p.animated), (6, true));
        assert_eq!((p.width, p.height), (64, 48));
    }

    #[test]
    fn the_main_brand_picks_the_still_or_the_animation() {
        let mut file = moving_file();
        for (brand, frames) in [(b"avis", 6), (b"avif", 1), (b"mif1", 6), (b"msf1", 6)] {
            file[8..12].copy_from_slice(brand);
            assert_eq!(frames_of(&file, &limits()).unwrap().len(), frames);
        }
    }

    #[test]
    fn pictures_laid_over_each_other_are_refused_before_the_parser_reads_them() {
        let (colour, _) = streams(&halves(64, 64, true));
        let layer = Item {
            kind: b"av01",
            data: colour,
            props: vec![ispe(64, 64), av1c()],
            links: vec![],
        };
        let file = file_of(&[
            Item {
                kind: b"iovl",
                data: vec![0; 24],
                props: vec![ispe(64, 64)],
                links: vec![(b"dimg", vec![2, 2])],
            },
            layer,
        ]);
        assert_eq!(check_tables(&file, &limits()), Err(UNREADABLE));
        assert_eq!(frames_of(&file, &limits()).unwrap_err(), UNREADABLE);
    }

    #[test]
    fn a_grid_is_put_together_with_its_alpha() {
        let whole = halves(100, 64, true);
        let frames = frames_of(&grid_file(true), &limits()).unwrap();
        assert_eq!(frames[0].0.dimensions(), (100, 64));
        for at in [(5, 5), (60, 5), (70, 5), (95, 5), (5, 60), (95, 60)] {
            assert_near(&frames[0].0, at, *whole.get_pixel(at.0, at.1));
        }
        // Alpha that isn't tied to the picture is never dropped in silence.
        assert_eq!(
            frames_of(&grid_file(false), &limits()).unwrap_err(),
            UNREADABLE_ALPHA
        );
    }

    #[test]
    fn a_picture_is_cut_turned_and_mirrored_in_that_order() {
        let clap = |w: u32, h: u32, x: i32, y: i32| {
            let mut out = Vec::new();
            for (n, d) in [(w as i32, 1), (h as i32, 1), (x, 1), (y, 1i32)] {
                out.extend([n.to_be_bytes(), d.to_be_bytes()].concat());
            }
            bx(b"clap", &out)
        };
        let whole = halves(64, 48, true);
        let see = |more: &[Vec<u8>]| {
            let mut frames = frames_of(&with_props(more), &limits()).unwrap();
            frames.remove(0).0
        };
        // Clockwise by three quarters is anticlockwise by one.
        let turned = imageops::rotate270(&whole);
        let got = see(&[bx(b"irot", &[1])]);
        assert_eq!(got.dimensions(), (48, 64));
        for at in [(5, 5), (5, 58), (42, 5), (42, 58)] {
            assert_near(&got, at, *turned.get_pixel(at.0, at.1));
        }
        let mirrored = imageops::flip_vertical(&turned);
        let got = see(&[bx(b"imir", &[0]), bx(b"irot", &[1])]);
        for at in [(5, 5), (5, 58), (42, 5), (42, 58)] {
            assert_near(&got, at, *mirrored.get_pixel(at.0, at.1));
        }
        // The right half, 32×48, its centre 16 px right of the picture's; then on its side.
        let got = see(&[clap(32, 48, 16, 0), bx(b"irot", &[1])]);
        assert_eq!(got.dimensions(), (48, 32));
        assert_near(&got, (5, 28), BLUE);
        assert_near(&got, (5, 3), BLUE);
        // One that leaves the picture is ignored.
        assert_eq!(see(&[clap(32, 48, 17, 0)]).dimensions(), (64, 48));
    }

    #[test]
    fn the_limits_are_checked_before_decoding() {
        // The pictures are zeroed, so anything decoded first would be another error.
        let blank = |mut file: Vec<u8>| {
            let at = file.windows(4).position(|w| w == b"mdat").unwrap() + 4;
            file[at..].fill(0x0a);
            file
        };
        let (moving, still) = (
            blank(moving_file()),
            blank(still_file(&halves(64, 16, true))),
        );
        let refused = |file: &[u8], change: &dyn Fn(&mut Limits)| {
            let mut l = limits();
            change(&mut l);
            frames_of(file, &l).unwrap_err()
        };
        let message = |err: MediaError| match err {
            MediaError::TooLarge(m) | MediaError::BadShape(m) => m,
            err => panic!("{err:?}"),
        };
        for file in [&moving, &still] {
            let err = refused(file, &|l| l.max_side = 40);
            assert!(message(err).contains("over the 40×40 px limit"));
        }
        let err = refused(&moving, &|l| l.max_frames = 5);
        assert!(message(err).contains("limit of 5 frames"));
        let err = refused(&moving, &|l| l.max_total_pixels = 64 * 48 * 5);
        assert!(message(err).contains("total pixels"));
        let err = refused(&still, &|l| l.max_aspect = Some(3));
        assert!(message(err).contains("(3:1)"));
        // 950 ms as shown.
        let ok = moving_file();
        let mut l = limits();
        l.max_duration_ms = 950;
        assert_eq!(frames_of(&ok, &l).unwrap().len(), 6);
        let err = refused(&ok, &|l| l.max_duration_ms = 949);
        assert!(message(err).contains("maximum duration"));
    }

    #[test]
    fn a_broken_frame_is_an_error_not_a_shorter_animation() {
        let file = moving_file();
        let parser = AvifParser::from_bytes(&file).unwrap();
        for index in 0..6 {
            let sample = parser.frame(index).unwrap();
            for data in [&sample.data, sample.alpha_data.as_ref().unwrap()] {
                let at = file
                    .windows(data.len())
                    .position(|w| w == &data[..])
                    .unwrap();
                let mut broken = file.clone();
                // No picture in it at all: a lone temporal delimiter and padding.
                broken[at..at + data.len()].fill(0);
                broken[at] = 0x12;
                assert!(
                    matches!(frames_of(&broken, &limits()), Err(MediaError::Invalid(_))),
                    "frame {index}"
                );
            }
        }
    }

    #[test]
    fn damaged_files_never_panic() {
        // A panic on the decoding thread comes back as this error.
        let check = |file: &[u8]| {
            if let Err(err) = frames_of(file, &limits()) {
                assert!(!err.to_string().contains("gave up"));
            }
        };
        for file in [moving_file(), grid_file(true), with_props(&[])] {
            for cut in (0..file.len()).step_by(file.len() / 40) {
                check(&file[..cut]);
            }
            for at in (0..file.len()).step_by(file.len() / 150) {
                let mut bad = file.clone();
                bad[at] ^= 0xff;
                check(&bad);
            }
        }
    }

    #[test]
    fn a_stream_of_another_size_is_refused() {
        let (colour, _) = streams(&halves(64, 48, true));
        for (w, h) in [(48, 64), (128, 96), (32, 32)] {
            let file = file_of(&[Item {
                kind: b"av01",
                data: colour.clone(),
                props: vec![ispe(w, h), av1c()],
                links: vec![],
            }]);
            assert!(matches!(
                frames_of(&file, &limits()),
                Err(MediaError::Invalid(_))
            ));
        }
    }

    #[test]
    fn a_picture_over_its_memory_is_too_large_not_broken() {
        let (colour, _) = streams(&halves(64, 48, true));
        let refused = single_picture(&colour, (64, 48), Layers::default(), 1000);
        assert!(matches!(refused, Err(MediaError::TooLarge(_))));
    }

    #[test]
    fn the_caller_can_stop() {
        let mut seen = 0;
        let stopped = decode_frames(&moving_file(), &limits(), &mut |_, _, _| {
            seen += 1;
            if seen == 2 {
                return Err(MediaError::Cancelled);
            }
            Ok(())
        });
        assert_eq!(stopped.unwrap_err(), MediaError::Cancelled);
        assert_eq!(seen, 2);
    }

    #[test]
    fn hidden_pictures_are_counted() {
        // A frame block of one byte.
        let frame = [0x32, 1, 0];
        assert!(Work::new(1).add(&frame.repeat(10)).is_ok());
        assert!(Work::new(1).add(&frame.repeat(11)).is_err());
        // All samples of a track share the count.
        let mut work = Work::new(2);
        assert!(work.add(&frame.repeat(12)).is_ok());
        assert!(work.add(&frame).is_err());
        // A block longer than its sample, and a length that never ends.
        assert!(Work::new(1).add(&[0x32, 5, 0]).is_err());
        assert!(Work::new(1).add(&[0x32, 0x80]).is_err());
    }

    #[test]
    fn tables_that_would_fill_the_memory_are_refused() {
        // 64 million samples in twelve bytes, on their own and in another table's padding.
        let stsz = full(b"stsz", 0, &[0, 0, 0, 1, 4, 0, 0, 0]);
        let hidden = full(b"mdhd", 0, &[&[0; 20][..], &stsz].concat());
        for inner in [stsz, hidden] {
            let file = [bx(b"ftyp", b"avis\0\0\0\0avis"), bx(b"moov", &inner)].concat();
            assert!(matches!(
                frames_of(&file, &limits()),
                Err(MediaError::TooLarge(_))
            ));
        }
        // An item made of the whole file, many times over.
        let mut iloc = vec![0, 0, 0, 0, 0x44, 0, 0, 1, 0, 1, 0, 0, 0, 3];
        for _ in 0..3 {
            iloc.extend([0, 0, 0, 0, 0, 0, 0, 100]);
        }
        assert!(!items_fit(&iloc, 299));
        assert!(items_fit(&iloc, 300));
    }

    #[test]
    fn tables_inside_each_other_are_not_all_read() {
        // Many item tables, each reaching to the end of the same large box.
        let one = [&[0xff; 4][..], b"iloc", &[0; 16]].concat();
        let region = [&[0; 4][..], &one.repeat(10_000)].concat();
        let mut tables = Tables::default();
        assert!(tables.scan(&region, region.len(), &limits()).is_err());
        // It stopped at the first one, which is over the limit on its own.
        assert_eq!(tables.places, region.len() - 12);
        let file = [
            bx(b"ftyp", b"avif\0\0\0\0avif"),
            full(b"meta", 0, &bx(b"free", &region)),
        ];
        assert!(frames_of(&file.concat(), &limits()).is_err());
    }
}
