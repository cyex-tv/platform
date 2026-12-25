//! Real AVIF files from encoders other than ours, read back through the public API and compared
//! with another decoder's picture of each. `avif/README.md` says how each was made.

use std::path::PathBuf;

use cyex_tv_media::{Format, Limits, MediaError, decode_frames, probe};
use image::RgbaImage;

/// How far from the reference a channel may be.
#[derive(Clone, Copy)]
struct Close {
    /// The average over every channel of every visible pixel.
    mean: f64,
    /// Any one channel.
    max: u8,
}

/// Nothing to round but the colour matrix.
const EXACT: Close = Close { mean: 0.0, max: 0 };
/// Full-resolution chroma: rounding only.
const NEAR: Close = Close { mean: 0.8, max: 3 };
/// Against a browser's own colour conversion.
const BROWSER: Close = Close { mean: 1.5, max: 3 };
/// Going to sRGB, one level of chroma rounding at a hard edge is several in a red near the edge of
/// the gamut.
const P3_420: Close = Close { mean: 1.0, max: 8 };

fn read(name: &str) -> Vec<u8> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/avif");
    std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The reference frames of `name`: one PNG, the frames top to bottom.
fn reference(name: &str) -> RgbaImage {
    image::load_from_memory(&read(&format!("{name}.png")))
        .unwrap()
        .to_rgba8()
}

/// Decodes `name` and holds its size, frame delays and pixels against what is expected. A still
/// has no delays.
fn check(name: &str, width: u32, height: u32, delays: &[u32], close: Close) {
    let bytes = read(&format!("{name}.avif"));
    let frames = delays.len().max(1) as u32;
    let want = reference(name);
    assert_eq!(
        want.dimensions(),
        (width, height * frames),
        "{name}: reference"
    );

    let mut got: Vec<(RgbaImage, u32)> = Vec::new();
    let (canvas, count) = decode_frames(&bytes, &Limits::builtin_paint(), &mut |_, frame, ms| {
        got.push((frame, ms));
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(canvas.format, Format::Avif, "{name}");
    assert_eq!(
        (canvas.width, canvas.height),
        (width, height),
        "{name}: size"
    );
    assert_eq!(
        (count, got.len() as u32),
        (frames, frames),
        "{name}: frames"
    );
    let shown: Vec<u32> = got.iter().map(|f| f.1).collect();
    let expected = if delays.is_empty() {
        vec![0]
    } else {
        delays.to_vec()
    };
    assert_eq!(shown, expected, "{name}: delays");

    let (mut sum, mut channels, mut worst) = (0u64, 0u64, (0u8, 0, 0, 0, [0u8; 4], [0u8; 4]));
    for (n, (frame, _)) in got.iter().enumerate() {
        assert_eq!(frame.dimensions(), (width, height), "{name}: frame {n}");
        for (x, y, px) in frame.enumerate_pixels() {
            let (a, b) = (px.0, want.get_pixel(x, y + n as u32 * height).0);
            for c in 0..4 {
                // The colour under a fully transparent pixel is never seen.
                if c < 3 && a[3] == 0 && b[3] == 0 {
                    continue;
                }
                let d = a[c].abs_diff(b[c]);
                sum += u64::from(d);
                channels += 1;
                if d > worst.0 {
                    worst = (d, n, x, y, a, b);
                }
            }
        }
    }
    let mean = sum as f64 / channels.max(1) as f64;
    let (max, n, x, y, a, b) = worst;
    assert!(
        mean <= close.mean && max <= close.max,
        "{name}: mean {mean:.2} (limit {}), max {max} (limit {}) in frame {n} at {x},{y}: got {a:?}, want {b:?}",
        close.mean,
        close.max,
    );

    let probed = probe(&bytes, &Limits::builtin_paint()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        (
            probed.format,
            probed.width,
            probed.height,
            probed.frames,
            probed.animated
        ),
        (Format::Avif, width, height, frames, frames > 1),
        "{name}: probe"
    );
    assert!(
        probed.first_frame == got[0].0,
        "{name}: probe's first frame"
    );
}

macro_rules! files {
    ($($test:ident: $name:literal, $w:literal x $h:literal, $delays:expr, $close:expr;)*) => {$(
        #[test]
        fn $test() {
            check($name, $w, $h, &$delays, $close);
        }
    )*};
}

files! {
    still_420_limited: "still-420-limited", 64 x 48, [], NEAR;
    still_420_full: "still-420-full", 64 x 48, [], NEAR;
    still_422: "still-422", 64 x 48, [], NEAR;
    still_444_limited: "still-444-limited", 64 x 48, [], NEAR;
    still_444_full_bt601: "still-444-full-601", 64 x 48, [], NEAR;
    still_10bit_420: "still-10bit-420", 64 x 48, [], NEAR;
    still_10bit_444_full: "still-10bit-444-full", 64 x 48, [], NEAR;
    still_12bit: "still-12bit", 64 x 48, [], NEAR;
    odd_33x65_420: "odd-33x65-420", 33 x 65, [], NEAR;
    odd_33x65_alpha: "odd-33x65-alpha", 33 x 65, [], NEAR;
    odd_1x1: "odd-1x1", 1 x 1, [], NEAR;
    grey: "grey", 64 x 48, [], NEAR;
    grey_10bit_limited: "grey-10bit-limited", 64 x 48, [], NEAR;
    film_grain: "grain", 96 x 64, [], NEAR;
    square: "square-72", 72 x 72, [], NEAR;
    alpha_420: "alpha-420", 64 x 48, [], NEAR;
    alpha_444: "alpha-444", 64 x 48, [], NEAR;
    lossless_identity: "lossless", 64 x 48, [], EXACT;
    lossless_identity_alpha: "lossless-alpha", 64 x 48, [], EXACT;
    turned_90: "irot-90", 48 x 64, [], NEAR;
    turned_180: "irot-180", 64 x 48, [], NEAR;
    turned_270: "irot-270", 48 x 64, [], NEAR;
    mirrored_top_bottom: "imir-0", 64 x 48, [], NEAR;
    mirrored_left_right: "imir-1", 64 x 48, [], NEAR;
    turned_and_mirrored: "irot-imir", 48 x 64, [], NEAR;
    grid_2x2_cropped: "grid-2x2", 120 x 100, [], NEAR;
    cut_to_clap: "clap", 40 x 30, [], NEAR;
    cut_then_turned: "clap-irot", 30 x 40, [], NEAR;
    grid_with_alpha_grid: "grid-alpha", 100 x 64, [], NEAR;
    display_p3: "tag-p3", 16 x 16, [], BROWSER;
    bt2020: "tag-bt2020", 16 x 16, [], BROWSER;
    hdr_pq: "tag-pq", 16 x 16, [], BROWSER;
    hdr_hlg: "tag-hlg", 16 x 16, [], BROWSER;
    display_p3_420: "p3-420", 64 x 48, [], P3_420;
    display_p3_alpha: "p3-alpha", 64 x 48, [], P3_420;
    animated: "anim", 48 x 32, [100; 6], NEAR;
    animated_alpha: "anim-alpha", 48 x 32, [100; 6], NEAR;
    animated_variable_delays: "anim-vfr", 48 x 32, [40, 200, 30, 500, 120], NEAR;
    animated_10bit: "anim-10bit", 48 x 32, [100; 4], NEAR;
    animated_predicted_frames: "anim-inter", 48 x 32, [100; 12], NEAR;
    animated_film_grain: "anim-grain", 64 x 48, [100; 4], NEAR;
    animated_square: "square-anim-72", 72 x 72, [100; 4], NEAR;
}

/// The file's main brand says whether the still item or the movie is the picture, as in a browser.
#[test]
fn still_or_movie_by_main_brand() {
    let mut bytes = read("still-and-track.avif");
    for (brand, frames) in [(b"avif", 1), (b"avis", 6), (b"mif1", 6), (b"msf1", 6)] {
        bytes[8..12].copy_from_slice(brand);
        let got = probe(&bytes, &Limits::builtin_paint()).unwrap();
        assert_eq!(got.frames, frames, "{brand:?}");
        let magenta = got.first_frame.get_pixel(24, 16).0;
        let is_still = magenta[0] > 250 && magenta[1] < 5 && magenta[2] > 230;
        assert_eq!(is_still, frames == 1, "{brand:?}: {magenta:?}");
    }
}

/// Edge draws these two; we say we don't.
#[test]
fn overlays_and_per_tile_alpha_are_refused() {
    for name in ["overlay.avif", "grid-tile-alpha.avif"] {
        let got = probe(&read(name), &Limits::builtin_paint()).map(|p| (p.width, p.height));
        assert!(
            matches!(got, Err(MediaError::Unsupported(_))),
            "{name}: {got:?}"
        );
    }
}

/// The limits hold for AVIF as for the other formats.
#[test]
fn over_a_limit_is_refused() {
    let limits = Limits {
        max_side: 63,
        ..Limits::builtin_paint()
    };
    refused(read("still-420-limited.avif"), &limits);
    let limits = Limits {
        max_frames: 5,
        ..Limits::builtin_paint()
    };
    refused(read("anim.avif"), &limits);
    let limits = Limits {
        max_duration_ms: 889,
        ..Limits::builtin_paint()
    };
    refused(read("anim-vfr.avif"), &limits);
}

fn refused(bytes: Vec<u8>, limits: &Limits) {
    let got = probe(&bytes, limits).map(|p| (p.width, p.height, p.frames));
    assert!(matches!(got, Err(MediaError::TooLarge(_))), "{got:?}");
}
