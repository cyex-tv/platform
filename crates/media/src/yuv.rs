//! One decoded AV1 picture as RGBA (ADR 0095).
//!
//! Follows what Chromium shows: libavif's matrices and defaults, its bilinear chroma upsampling
//! (chroma centred between the luma pixels, whatever position the stream states), and a conversion
//! to sRGB when the picture says it is wide gamut or HDR. The maths work on plain slices, a row at
//! a time, in loops the compiler can vectorise.

use image::RgbaImage;
use rav1d_safe::{Frame, PixelLayout, Planes};

use crate::MediaError;

/// The colours the container states (its `nclx`), which win over the AV1 stream's own. CICP codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Colour {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

/// `colour` as sRGB pixels with straight alpha from `alpha`'s luma (opaque without one).
/// `premultiplied`: the colours were already multiplied by the alpha, so they are divided back.
///
/// Allocates 4 bytes a pixel: the caller checks the size against its limits first.
pub(crate) fn to_rgba(
    colour: &Frame,
    alpha: Option<&Frame>,
    stated: Option<Colour>,
    premultiplied: bool,
) -> Result<RgbaImage, MediaError> {
    let (width, height) = (colour.width(), colour.height());
    if alpha.is_some_and(|a| (a.width(), a.height()) != (width, height)) {
        return Err(MediaError::Invalid(
            "the picture and its transparency differ in size".into(),
        ));
    }
    let convert =
        |alpha: Option<AlphaRows<'_>>| convert_frame(colour, alpha, stated, premultiplied);
    let pixels = match alpha.map(|a| (a.planes(), a.bit_depth(), a.raw_color_info().full_range)) {
        None => convert(None),
        Some((Planes::Depth8(planes), depth, full_range)) => {
            let view = planes.y();
            let plane = Plane::new(view.as_slice(), view.stride());
            convert(Some(&mut |y, out| {
                alpha_row(plane, y, depth, full_range, out)
            }))
        }
        Some((Planes::Depth16(planes), depth, full_range)) => {
            let view = planes.y();
            let plane = Plane::new(view.as_slice(), view.stride());
            convert(Some(&mut |y, out| {
                alpha_row(plane, y, depth, full_range, out)
            }))
        }
    };
    pixels
        .and_then(|pixels| RgbaImage::from_raw(width, height, pixels))
        .ok_or_else(|| MediaError::Invalid("the picture is incomplete".into()))
}

fn convert_frame(
    frame: &Frame,
    alpha: Option<AlphaRows<'_>>,
    stated: Option<Colour>,
    premultiplied: bool,
) -> Option<Vec<u8>> {
    // All or nothing, as in libavif: an `nclx` that says "unspecified" still wins.
    let raw = frame.raw_color_info();
    let tags = stated.unwrap_or(Colour {
        primaries: raw.primaries.into(),
        transfer: raw.transfer_characteristics.into(),
        matrix: raw.matrix_coefficients.into(),
        full_range: raw.full_range,
    });
    // The same for both sample types; the views only lend their samples, so they stay here.
    macro_rules! convert_planes {
        ($planes:expr) => {{
            let (y, u, v) = ($planes.y(), $planes.u(), $planes.v());
            let picture = Picture {
                size: (frame.width() as usize, frame.height() as usize),
                depth: frame.bit_depth(),
                subsampling: match frame.pixel_layout() {
                    PixelLayout::I400 => Subsampling::Grey,
                    PixelLayout::I420 => Subsampling::Both,
                    PixelLayout::I422 => Subsampling::Horizontal,
                    PixelLayout::I444 => Subsampling::None,
                },
                y: Plane::new(y.as_slice(), y.stride()),
                u: u.as_ref().map(|p| Plane::new(p.as_slice(), p.stride())),
                v: v.as_ref().map(|p| Plane::new(p.as_slice(), p.stride())),
            };
            convert(&picture, tags, alpha, premultiplied)
        }};
    }
    match frame.planes() {
        Planes::Depth8(planes) => convert_planes!(planes),
        Planes::Depth16(planes) => convert_planes!(planes),
    }
}

/// Fills a row of 8-bit alpha; `None` when the plane has no such row.
type AlphaRows<'a> = &'a mut dyn FnMut(usize, &mut [u8]) -> Option<()>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subsampling {
    Grey,
    None,
    Horizontal,
    Both,
}

/// Samples in rows of `stride`, the padding at the end of each included.
#[derive(Clone, Copy)]
struct Plane<'a, T> {
    samples: &'a [T],
    stride: usize,
}

impl<'a, T> Plane<'a, T> {
    fn new(samples: &'a [T], stride: usize) -> Self {
        Self { samples, stride }
    }

    /// The first `width` samples of row `y`, if the plane has them.
    fn row(&self, y: usize, width: usize) -> Option<&'a [T]> {
        if width > self.stride {
            return None;
        }
        let start = y.checked_mul(self.stride)?;
        self.samples.get(start..start.checked_add(width)?)
    }
}

struct Picture<'a, T> {
    size: (usize, usize),
    depth: u8,
    subsampling: Subsampling,
    y: Plane<'a, T>,
    u: Option<Plane<'a, T>>,
    v: Option<Plane<'a, T>>,
}

/// Every pixel as RGBA, or `None` when a plane is smaller than the picture.
fn convert<T: Copy + Into<u16>>(
    picture: &Picture<'_, T>,
    tags: Colour,
    mut alpha: Option<AlphaRows<'_>>,
    premultiplied: bool,
) -> Option<Vec<u8>> {
    let (width, height) = picture.size;
    if width == 0 || height == 0 {
        return None;
    }
    // Before allocating for a size the planes don't back.
    picture.y.row(height - 1, width)?;
    let row_bytes = width.checked_mul(4)?;
    let mut out = vec![0; row_bytes.checked_mul(height)?];
    let matrix = yuv_matrix(tags, picture.depth, picture.subsampling);
    let to_srgb = ToSrgb::new(tags);

    let chroma_width = width.div_ceil(2);
    let mut blend = vec![0u16; chroma_width];
    let mut wide_u = vec![0u16; width];
    let mut wide_v = vec![0u16; width];
    let mut alphas = vec![255u8; width];
    let mut rgb = [vec![0f32; width], vec![0f32; width], vec![0f32; width]];

    for (y, out) in out.chunks_exact_mut(row_bytes).enumerate() {
        let luma = picture.y.row(y, width)?;
        match picture.subsampling {
            Subsampling::Grey => matrix_row(luma, luma, luma, &matrix, &mut rgb),
            Subsampling::None => {
                let u = picture.u?.row(y, width)?;
                let v = picture.v?.row(y, width)?;
                matrix_row(luma, u, v, &matrix, &mut rgb);
            }
            Subsampling::Horizontal => {
                for (plane, wide) in [(picture.u?, &mut wide_u), (picture.v?, &mut wide_v)] {
                    for (to, &s) in blend.iter_mut().zip(plane.row(y, chroma_width)?) {
                        *to = s.into();
                    }
                    widen(&blend, wide);
                }
                matrix_row(luma, &wide_u, &wide_v, &matrix, &mut rgb);
            }
            Subsampling::Both => {
                let near = y / 2;
                let far = if y % 2 == 0 {
                    near.saturating_sub(1)
                } else {
                    (near + 1).min(height.div_ceil(2) - 1)
                };
                for (plane, wide) in [(picture.u?, &mut wide_u), (picture.v?, &mut wide_v)] {
                    let near = plane.row(near, chroma_width)?;
                    let far = plane.row(far, chroma_width)?;
                    for ((to, &n), &f) in blend.iter_mut().zip(near).zip(far) {
                        *to = weigh(n.into(), f.into());
                    }
                    widen(&blend, wide);
                }
                matrix_row(luma, &wide_u, &wide_v, &matrix, &mut rgb);
            }
        }
        if let Some(read) = alpha.as_mut() {
            read(y, &mut alphas)?;
            if premultiplied {
                unpremultiply_row(&mut rgb, &alphas);
            }
        }
        if let Some(to_srgb) = &to_srgb {
            to_srgb.row(&mut rgb);
        }
        pack_row(&rgb, &alphas, out);
    }
    Some(out)
}

/// Three quarters `near`, one quarter `far`, times 4. Two rounds of a 12-bit sample fit 16 bits;
/// samples above their depth (a broken stream) wrap instead of panicking.
#[inline(always)]
fn weigh(near: u16, far: u16) -> u16 {
    near.wrapping_mul(3).wrapping_add(far)
}

/// Twice as many samples across, times 4: each lies a quarter of the way to its other neighbour,
/// and the outermost ones repeat the edge.
fn widen(from: &[u16], to: &mut [u16]) {
    let (Some(&first), Some(&last)) = (from.first(), from.last()) else {
        return;
    };
    let Some((edge, rest)) = to.split_first_mut() else {
        return;
    };
    *edge = weigh(first, first);
    let (pairs, odd) = rest.as_chunks_mut::<2>();
    for (out, two) in pairs.iter_mut().zip(from.windows(2)) {
        out[0] = weigh(two[0], two[1]);
        out[1] = weigh(two[1], two[0]);
    }
    if let [out] = odd {
        *out = weigh(last, last);
    }
}

/// Each of R, G and B as `y * m[0] + u * m[1] + v * m[2] + m[3]`, in 0..=255.
type Matrix = [[f32; 4]; 3];

/// From samples as stored to RGB. The chroma of subsampled pictures arrives scaled up by
/// [`widen`] (4) and the blend of two rows (another 4).
fn yuv_matrix(tags: Colour, depth: u8, subsampling: Subsampling) -> Matrix {
    let step = f64::from(1u32 << (depth.clamp(8, 12) - 8));
    let max = 256.0 * step - 1.0;
    let (black, luma_range, chroma_range) = if tags.full_range {
        (0.0, max, max)
    } else {
        (16.0 * step, 219.0 * step, 224.0 * step)
    };
    let luma = 255.0 / luma_range;
    let black = -black * luma;

    if subsampling == Subsampling::Grey {
        return [[luma as f32, 0.0, 0.0, black as f32]; 3];
    }
    // Only full-size chroma can hold blue and red; elsewhere the tag is wrong.
    if tags.matrix == 0 && subsampling == Subsampling::None {
        let (luma, black) = (luma as f32, black as f32);
        return [
            [0.0, 0.0, luma, black],
            [luma, 0.0, 0.0, black],
            [0.0, luma, 0.0, black],
        ];
    }

    let scale = match subsampling {
        Subsampling::Both => 16.0,
        Subsampling::Horizontal => 4.0,
        Subsampling::Grey | Subsampling::None => 1.0,
    };
    let chroma = 255.0 / chroma_range;
    let middle = 128.0 * step;
    // How much of U and V goes into each of R, G and B.
    let weights = if tags.matrix == 8 {
        // YCgCo
        [[-1.0, 1.0], [1.0, 0.0], [-1.0, -1.0]]
    } else {
        let (kr, kb) = luma_weights(tags);
        let kg = 1.0 - kr - kb;
        [
            [0.0, 2.0 * (1.0 - kr)],
            [-2.0 * (1.0 - kb) * kb / kg, -2.0 * (1.0 - kr) * kr / kg],
            [2.0 * (1.0 - kb), 0.0],
        ]
    };
    weights.map(|[u, v]| {
        [
            luma as f32,
            (u * chroma / scale) as f32,
            (v * chroma / scale) as f32,
            (black - (u + v) * chroma * middle) as f32,
        ]
    })
}

/// The shares of red and blue in luma. Unspecified and unusual matrices are BT.601, as in libavif.
fn luma_weights(tags: Colour) -> (f64, f64) {
    match tags.matrix {
        1 => (0.2126, 0.0722),
        4 => (0.30, 0.11),
        7 => (0.212, 0.087),
        9 | 10 => (0.2627, 0.0593),
        // Derived from the primaries.
        12 | 13 => {
            let [_, [kr, _, kb], _] = rgb_to_xyz(primaries(tags.primaries).unwrap_or(BT709));
            (kr, kb)
        }
        _ => (0.299, 0.114),
    }
}

fn matrix_row<Y, C>(y: &[Y], u: &[C], v: &[C], m: &Matrix, rgb: &mut [Vec<f32>; 3])
where
    Y: Copy + Into<u16>,
    C: Copy + Into<u16>,
{
    for (m, out) in m.iter().zip(rgb) {
        for (((out, &y), &u), &v) in out.iter_mut().zip(y).zip(u).zip(v) {
            let (y, u, v): (u16, u16, u16) = (y.into(), u.into(), v.into());
            let value = f32::from(y) * m[0] + f32::from(u) * m[1] + f32::from(v) * m[2] + m[3];
            *out = value.clamp(0.0, 255.0);
        }
    }
}

/// Rounds a value in 0..=255. Adding 2^23 leaves the rounded number in the lowest bits, which
/// vectorises where a cast doesn't.
#[inline(always)]
fn round(value: f32) -> u32 {
    (value + 8_388_608.0).to_bits() & 0xff
}

fn alpha_row<T: Copy + Into<u16>>(
    plane: Plane<'_, T>,
    y: usize,
    depth: u8,
    full_range: bool,
    out: &mut [u8],
) -> Option<()> {
    let tags = Colour {
        primaries: 2,
        transfer: 2,
        matrix: 2,
        full_range,
    };
    let [[scale, _, _, black], ..] = yuv_matrix(tags, depth, Subsampling::Grey);
    let row = plane.row(y, out.len())?;
    for (out, &a) in out.iter_mut().zip(row) {
        let value = f32::from(a.into()) * scale + black;
        *out = round(value.clamp(0.0, 255.0)) as u8;
    }
    Some(())
}

/// Divides the alpha back out. Nothing is left of a fully transparent pixel's colour.
fn unpremultiply_row(rgb: &mut [Vec<f32>; 3], alphas: &[u8]) {
    for channel in rgb {
        for (value, &a) in channel.iter_mut().zip(alphas) {
            // Transparent pixels multiply by 0 instead of dividing by it.
            let visible = f32::from(u8::from(a != 0));
            let gain = 255.0 * visible / f32::from(a.max(1));
            *value = (*value * gain).min(255.0);
        }
    }
}

fn pack_row(rgb: &[Vec<f32>; 3], alphas: &[u8], out: &mut [u8]) {
    let [r, g, b] = rgb;
    let pixels = out.as_chunks_mut::<4>().0.iter_mut();
    for ((((out, &r), &g), &b), &a) in pixels.zip(r).zip(g).zip(b).zip(alphas) {
        let pixel = round(r) | round(g) << 8 | round(b) << 16 | u32::from(a) << 24;
        *out = pixel.to_le_bytes();
    }
}

/// x and y of red, green, blue and white.
type Primaries = [[f64; 2]; 4];

const D65: [f64; 2] = [0.3127, 0.3290];
const BT709: Primaries = [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06], D65];

/// `None` for sRGB's own and for codes that say nothing.
fn primaries(code: u16) -> Option<Primaries> {
    const C: [f64; 2] = [0.310, 0.316];
    Some(match code {
        4 => [[0.67, 0.33], [0.21, 0.71], [0.14, 0.08], C],
        5 => [[0.64, 0.33], [0.29, 0.60], [0.15, 0.06], D65],
        6 | 7 => [[0.630, 0.340], [0.310, 0.595], [0.155, 0.070], D65],
        8 => [[0.681, 0.319], [0.243, 0.692], [0.145, 0.049], C],
        9 => [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046], D65],
        11 => [
            [0.680, 0.320],
            [0.265, 0.690],
            [0.150, 0.060],
            [0.314, 0.351],
        ],
        12 => [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060], D65],
        22 => [[0.630, 0.340], [0.295, 0.605], [0.155, 0.077], D65],
        _ => return None,
    })
}

type Matrix3 = [[f64; 3]; 3];

fn rgb_to_xyz([r, g, b, white]: Primaries) -> Matrix3 {
    let xyz = |[x, y]: [f64; 2]| [x / y, 1.0, (1.0 - x - y) / y];
    let (r, g, b, white) = (xyz(r), xyz(g), xyz(b), xyz(white));
    let columns = [0, 1, 2].map(|i| [r[i], g[i], b[i]]);
    let gains =
        invert(columns).map(|row| row[0] * white[0] + row[1] * white[1] + row[2] * white[2]);
    columns.map(|row| [row[0] * gains[0], row[1] * gains[1], row[2] * gains[2]])
}

fn invert(m: Matrix3) -> Matrix3 {
    let cofactor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det = m[0][0] * cofactor(0, 0) + m[0][1] * cofactor(0, 1) + m[0][2] * cofactor(0, 2);
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| cofactor(c, r) / det))
}

/// Nits of SDR white shown beside HDR (BT.2408), and the brightest that HDR is taken to be.
const SDR_WHITE: f64 = 203.0;
const HDR_PEAK: f64 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    Srgb,
    Gamma(f64),
    Linear,
    Pq,
    Hlg,
}

impl Curve {
    fn new(code: u16) -> Self {
        match code {
            4 => Self::Gamma(2.2),
            5 => Self::Gamma(2.8),
            8 => Self::Linear,
            16 => Self::Pq,
            18 => Self::Hlg,
            // Chromium shows the camera curves (BT.709 and its kin) as sRGB.
            _ => Self::Srgb,
        }
    }

    /// Light for a stored value in 0..=1. 1 is SDR white; PQ goes far above it. For HLG it is
    /// scene light, which [`ToSrgb::pixel`] turns into the display's: that takes all channels.
    fn light(self, e: f64) -> f64 {
        match self {
            Self::Srgb if e <= 0.04045 => e / 12.92,
            Self::Srgb => ((e + 0.055) / 1.055).powf(2.4),
            Self::Gamma(gamma) => e.powf(gamma),
            Self::Linear => e,
            Self::Pq => {
                let p = e.powf(1.0 / 78.84375);
                let light = (p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p);
                light.powf(1.0 / 0.1593017578125) * 10_000.0 / SDR_WHITE
            }
            Self::Hlg if e <= 0.5 => e * e / 3.0,
            Self::Hlg => (((e - 0.55991073) / 0.17883277).exp() + 0.28466892) / 12.0,
        }
    }
}

/// How bright HDR light is shown in SDR, fitted to what Chromium shows: half as bright up to SDR
/// white, then rolling off to reach white at the peak.
fn tone_map(light: f32) -> f32 {
    if light <= 1.0 {
        return light * 0.5;
    }
    let range = ((HDR_PEAK / SDR_WHITE) as f32).ln();
    let t = (light.ln() / range).min(1.0);
    let (t2, t3) = (t * t, t * t * t);
    // A cubic from 0.5 to 1 that leaves the straight part at its own slope.
    0.5 + 0.5 * (3.0 * t2 - 2.0 * t3) + 0.5 * range * (t3 - 2.0 * t2 + t) + 0.58 * (t3 - t2)
}

/// Wide gamut and HDR pictures to sRGB, by tables: one from stored value to light, one back.
struct ToSrgb {
    curve: Curve,
    light: Vec<f32>,
    gamut: [[f32; 3]; 3],
    /// Luminance of the source's R, G and B.
    luminance: [f32; 3],
    encode: Vec<f32>,
}

impl ToSrgb {
    /// Steps between stored values: enough for 12 bits, and exact for 8.
    const LIGHT_STEPS: u16 = 255 * 16;
    const ENCODE_STEPS: u16 = u16::MAX;

    /// `None` when the picture is sRGB as it is, as almost all are.
    fn new(tags: Colour) -> Option<Self> {
        let curve = Curve::new(tags.transfer);
        let from = primaries(tags.primaries);
        if from.is_none() && curve == Curve::Srgb {
            return None;
        }
        let from = from.unwrap_or(BT709);
        let to_xyz = rgb_to_xyz(from);
        // sRGB with the source's white, so that greys stay grey.
        let from_xyz = invert(rgb_to_xyz([BT709[0], BT709[1], BT709[2], from[3]]));
        let gamut = from_xyz.map(|row| {
            [0, 1, 2].map(|c| (0..3).map(|i| row[i] * to_xyz[i][c]).sum::<f64>() as f32)
        });
        let light = (0..=Self::LIGHT_STEPS)
            .map(|i| curve.light(f64::from(i) / f64::from(Self::LIGHT_STEPS)) as f32)
            .collect();
        let encode = (0..=Self::ENCODE_STEPS)
            .map(|i| {
                let light = f64::from(i) / f64::from(Self::ENCODE_STEPS);
                let e = if light <= 0.003_130_8 {
                    light * 12.92
                } else {
                    1.055 * light.powf(1.0 / 2.4) - 0.055
                };
                (e * 255.0) as f32
            })
            .collect();
        Some(Self {
            curve,
            light,
            gamut,
            luminance: to_xyz[1].map(|l| l as f32),
            encode,
        })
    }

    fn row(&self, [r, g, b]: &mut [Vec<f32>; 3]) {
        for ((r, g), b) in r.iter_mut().zip(g).zip(b) {
            [*r, *g, *b] = self.pixel([*r, *g, *b]);
        }
    }

    /// 0..=255 in and out.
    #[inline]
    fn pixel(&self, rgb: [f32; 3]) -> [f32; 3] {
        let steps = f32::from(Self::LIGHT_STEPS) / 255.0;
        let mut light = rgb.map(|v| look_up(&self.light, v * steps));
        if self.curve == Curve::Hlg {
            // The BT.2100 display gamma at the assumed peak.
            let y: f32 = light.iter().zip(self.luminance).map(|(l, w)| l * w).sum();
            let gain = y.max(0.0).powf(0.2) * (HDR_PEAK / SDR_WHITE) as f32;
            light = light.map(|l| l * gain);
        }
        if matches!(self.curve, Curve::Pq | Curve::Hlg) {
            // By the brightest channel, so that hues stay.
            let top = light[0].max(light[1]).max(light[2]);
            if top > 0.0 {
                let gain = tone_map(top) / top;
                light = light.map(|l| l * gain);
            }
        }
        self.gamut.map(|m| {
            let l = light[0] * m[0] + light[1] * m[1] + light[2] * m[2];
            look_up(&self.encode, l * f32::from(Self::ENCODE_STEPS))
        })
    }
}

/// The entry nearest to `at`, the first or last beyond the ends.
#[inline(always)]
fn look_up(table: &[f32], at: f32) -> f32 {
    // The cast turns anything below 0 into 0.
    let index = (at + 0.5) as usize;
    table[index.min(table.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(matrix: u16, full_range: bool) -> Colour {
        Colour {
            primaries: 1,
            transfer: 13,
            matrix,
            full_range,
        }
    }

    /// One colour over a picture of `size`, with padded rows.
    fn flat<T: Copy + Into<u16>>(
        yuv: [T; 3],
        size: (usize, usize),
        depth: u8,
        subsampling: Subsampling,
        tags: Colour,
    ) -> Vec<u8> {
        let stride = size.0 + 5;
        let [y, u, v] = yuv.map(|s| vec![s; stride * size.1]);
        let chroma = subsampling != Subsampling::Grey;
        let picture = Picture {
            size,
            depth,
            subsampling,
            y: Plane::new(&y, stride),
            u: chroma.then(|| Plane::new(&u, stride)),
            v: chroma.then(|| Plane::new(&v, stride)),
        };
        convert(&picture, tags, None, false).unwrap()
    }

    fn one<T: Copy + Into<u16>>(yuv: [T; 3], depth: u8, tags: Colour) -> [u8; 3] {
        let out = flat(yuv, (1, 1), depth, Subsampling::None, tags);
        [out[0], out[1], out[2]]
    }

    /// The textbook forward conversion, to the nearest code.
    fn to_yuv(rgb: [f64; 3], (kr, kb): (f64, f64), depth: u8, full: bool) -> [u16; 3] {
        let [r, g, b] = rgb.map(|c| c / 255.0);
        let y = kr * r + (1.0 - kr - kb) * g + kb * b;
        let (u, v) = ((b - y) / (2.0 - 2.0 * kb), (r - y) / (2.0 - 2.0 * kr));
        let step = f64::from(1u32 << (depth - 8));
        let max = 256.0 * step - 1.0;
        let (black, luma, chroma) = if full {
            (0.0, max, max)
        } else {
            (16.0 * step, 219.0 * step, 224.0 * step)
        };
        let code = |v: f64| v.round().clamp(0.0, max) as u16;
        [
            code(black + y * luma),
            code(128.0 * step + u * chroma),
            code(128.0 * step + v * chroma),
        ]
    }

    #[test]
    fn known_reds() {
        // The usual 8-bit codes for pure red.
        assert_eq!(one([81u8, 90, 240], 8, tags(6, false)), [254, 0, 0]);
        assert_eq!(one([63u8, 102, 240], 8, tags(1, false)), [255, 1, 0]);
        assert_eq!(one([76u8, 85, 255], 8, tags(6, true)), [254, 0, 0]);
    }

    #[test]
    fn every_matrix_range_and_depth_round_trips() {
        let colours = [
            [255.0, 255.0, 255.0],
            [0.0, 0.0, 0.0],
            [255.0, 0.0, 0.0],
            [0.0, 255.0, 0.0],
            [0.0, 0.0, 255.0],
            [200.0, 120.0, 40.0],
            [17.0, 99.0, 180.0],
        ];
        for (matrix, weights) in [
            (1, (0.2126, 0.0722)),
            (2, (0.299, 0.114)),
            (5, (0.299, 0.114)),
            (6, (0.299, 0.114)),
            (9, (0.2627, 0.0593)),
        ] {
            for depth in [8, 10, 12] {
                for full in [false, true] {
                    for rgb in colours {
                        let yuv = to_yuv(rgb, weights, depth, full);
                        // Rounding to 8-bit codes alone costs up to 2 levels.
                        let slack = if depth == 8 { 2.0 } else { 1.0 };
                        for layout in [
                            Subsampling::None,
                            Subsampling::Horizontal,
                            Subsampling::Both,
                        ] {
                            let out = flat(yuv, (3, 3), depth, layout, tags(matrix, full));
                            for pixel in out.as_chunks::<4>().0 {
                                for (got, want) in pixel.iter().zip(rgb) {
                                    assert!(
                                        (f64::from(*got) - want).abs() <= slack,
                                        "{matrix} {depth} {full} {layout:?}: {pixel:?} for {rgb:?}"
                                    );
                                }
                                assert_eq!(pixel[3], 255);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn identity_is_green_blue_red() {
        assert_eq!(one([10u8, 20, 30], 8, tags(0, true)), [30, 10, 20]);
        assert_eq!(one([1023u16, 0, 512], 10, tags(0, true)), [128, 255, 0]);
        assert_eq!(one([16u8, 235, 126], 8, tags(0, false)), [128, 0, 255]);
        // Impossible with halved chroma, so it's read as unspecified.
        let grey = flat(
            [90u8, 128, 128],
            (2, 2),
            8,
            Subsampling::Both,
            tags(0, true),
        );
        assert_eq!(grey[..4], [90, 90, 90, 255]);
    }

    #[test]
    fn ycgco_and_derived_matrices() {
        // Red: Y 1/4, Cg -1/4, Co 1/2.
        assert_eq!(one([1024u16, 1024, 4095], 12, tags(8, true)), [255, 0, 0]);
        let derived = luma_weights(tags(12, true));
        assert!((derived.0 - 0.2126).abs() < 1e-3 && (derived.1 - 0.0722).abs() < 1e-3);
        let wide = luma_weights(Colour {
            primaries: 9,
            ..tags(12, true)
        });
        assert!((wide.0 - 0.2627).abs() < 1e-3 && (wide.1 - 0.0593).abs() < 1e-3);
    }

    #[test]
    fn grey_pictures() {
        let grey = |y: u16, depth, full| {
            flat([y, 0, 0], (1, 1), depth, Subsampling::Grey, tags(6, full))[..3].to_vec()
        };
        assert_eq!(grey(77, 8, true), [77; 3]);
        assert_eq!(grey(16, 8, false), [0; 3]);
        assert_eq!(grey(235, 8, false), [255; 3]);
        assert_eq!(grey(940, 10, false), [255; 3]);
        assert_eq!(grey(2048, 12, true), [128; 3]);
        // Codes outside the limited range stop at black and white.
        assert_eq!(grey(3, 8, false), [0; 3]);
        assert_eq!(grey(255, 8, false), [255; 3]);
    }

    #[test]
    fn chroma_is_blended_three_to_one() {
        let mut out = [0; 5];
        widen(&[0, 100, 200], &mut out);
        assert_eq!(out, [0, 100, 300, 500, 700]);
        let mut out = [0; 4];
        widen(&[0, 100], &mut out);
        assert_eq!(out, [0, 100, 300, 400]);
        let mut out = [0; 1];
        widen(&[4095 * 4], &mut out);
        assert_eq!(out, [65_520]);

        // A hard edge between two chroma rows, as Edge shows it.
        let (y, u, v) = ([128u8; 8], [128u8; 2], [200u8, 60]);
        let picture = Picture {
            size: (2, 4),
            depth: 8,
            subsampling: Subsampling::Both,
            y: Plane::new(&y, 2),
            u: Some(Plane::new(&u, 1)),
            v: Some(Plane::new(&v, 1)),
        };
        let out = convert(&picture, tags(5, true), None, false).unwrap();
        let rows = out.as_chunks::<8>().0.iter();
        let left: Vec<&[u8]> = rows.map(|row| &row[..3]).collect();
        assert_eq!(
            left,
            [
                [229, 77, 128],
                [180, 102, 128],
                [82, 152, 128],
                [33, 177, 128]
            ]
        );
    }

    /// What Edge shows for eight colours (10-bit, 4:4:4), by the tags of the picture.
    #[test]
    fn tagged_pictures_look_as_in_a_browser() {
        const CODES: [[u16; 3]; 8] = [
            [60, 128, 128],
            [128, 128, 128],
            [200, 128, 128],
            [100, 100, 180],
            [150, 160, 90],
            [90, 180, 120],
            [120, 90, 100],
            [220, 120, 140],
        ];
        type Shown = (&'static str, [u16; 3], bool, [[u8; 3]; 8]);
        #[rustfmt::skip]
        let shown: [Shown; 11] = [
            ("sRGB", [1, 13, 5], true, [[59, 60, 59], [127, 128, 127], [199, 200, 199], [172, 73, 50], [96, 166, 205], [78, 78, 181], [80, 153, 52], [236, 214, 205]]),
            ("unknown", [2, 2, 2], false, [[50, 51, 50], [129, 130, 129], [213, 214, 213], [180, 67, 40], [94, 174, 219], [73, 72, 190], [76, 159, 43], [255, 231, 220]]),
            ("BT.709", [1, 1, 1], true, [[59, 60, 59], [127, 128, 127], [199, 200, 199], [181, 81, 47], [89, 162, 208], [77, 84, 185], [75, 140, 49], [238, 215, 204]]),
            ("BT.709 limited", [1, 13, 1], false, [[50, 51, 50], [129, 130, 129], [213, 214, 213], [190, 76, 38], [87, 169, 222], [71, 79, 195], [70, 144, 40], [255, 232, 219]]),
            ("BT.601", [6, 6, 6], true, [[59, 60, 59], [127, 128, 127], [199, 200, 199], [168, 76, 49], [103, 166, 206], [80, 81, 181], [85, 151, 51], [234, 214, 204]]),
            ("P3", [12, 13, 1], true, [[59, 60, 59], [127, 128, 127], [199, 200, 199], [195, 73, 34], [58, 164, 213], [75, 84, 192], [46, 142, 27], [242, 214, 202]]),
            ("gamma 2.2", [1, 4, 1], true, [[57, 57, 56], [128, 129, 128], [200, 201, 200], [182, 80, 43], [89, 163, 209], [75, 83, 187], [74, 141, 45], [238, 217, 205]]),
            ("linear", [1, 8, 1], true, [[132, 133, 132], [187, 188, 187], [228, 229, 228], [219, 153, 119], [160, 208, 233], [149, 155, 221], [148, 196, 121], [247, 237, 231]]),
            ("BT.2020", [9, 14, 9], true, [[60, 60, 60], [128, 128, 128], [199, 199, 199], [215, 43, 35], [0, 172, 215], [53, 85, 195], [0, 148, 16], [251, 211, 203]]),
            ("PQ", [9, 16, 9], true, [[26, 26, 26], [131, 131, 131], [255, 255, 255], [255, 0, 0], [0, 130, 255], [0, 26, 255], [0, 178, 0], [255, 162, 145]]),
            ("HLG", [9, 18, 9], true, [[39, 39, 39], [99, 99, 99], [201, 201, 201], [179, 28, 24], [0, 143, 210], [34, 63, 162], [0, 115, 11], [255, 185, 173]]),
        ];
        let mut off = Vec::new();
        for (name, [primaries, transfer, matrix], full_range, shown) in shown {
            let tags = Colour {
                primaries,
                transfer,
                matrix,
                full_range,
            };
            for (code, shown) in CODES.iter().zip(shown) {
                let got = one(code.map(|c| c * 4), 10, tags);
                if got.iter().zip(shown).any(|(g, s)| g.abs_diff(s) > 3) {
                    off.push(format!("{name} {code:?}: {got:?}, shown {shown:?}"));
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    #[test]
    fn alpha_in_either_range_and_any_depth() {
        let mut out = [0; 4];
        let samples = [0u8, 16, 126, 235, 9, 9];
        alpha_row(Plane::new(&samples, 6), 0, 8, false, &mut out).unwrap();
        assert_eq!(out, [0, 0, 128, 255]);
        alpha_row(Plane::new(&samples, 6), 0, 8, true, &mut out).unwrap();
        assert_eq!(out, [0, 16, 126, 235]);
        let deep = [0u16, 512, 1023, 256];
        alpha_row(Plane::new(&deep, 4), 0, 10, true, &mut out).unwrap();
        assert_eq!(out, [0, 128, 255, 64]);
        assert!(alpha_row(Plane::new(&samples, 6), 1, 8, true, &mut out).is_none());
    }

    #[test]
    fn premultiplied_colours_are_divided_back() {
        let y = [64u8, 200, 50, 80];
        let picture = Picture {
            size: (4, 1),
            depth: 8,
            subsampling: Subsampling::Grey,
            y: Plane::new(&y, 4),
            u: None,
            v: None,
        };
        let alphas = [128u8, 100, 0, 255];
        let mut read = |_: usize, out: &mut [u8]| {
            out.copy_from_slice(&alphas);
            Some(())
        };
        let out = convert(&picture, tags(6, true), Some(&mut read), true).unwrap();
        let pixels = out.as_chunks::<4>().0.iter();
        let grey: Vec<[u8; 2]> = pixels.map(|p| [p[0], p[3]]).collect();
        assert_eq!(grey, [[128, 128], [255, 100], [0, 0], [80, 255]]);
        // Straight colours stay, under full transparency too.
        let out = convert(&picture, tags(6, true), Some(&mut read), false).unwrap();
        assert_eq!(out[8..12], [50, 50, 50, 0]);
    }

    #[test]
    fn any_geometry_is_fine() {
        for width in 1..=9 {
            for height in 1..=5 {
                for layout in [
                    Subsampling::Grey,
                    Subsampling::None,
                    Subsampling::Horizontal,
                    Subsampling::Both,
                ] {
                    let size = (width, height);
                    let out = flat([128u8; 3], size, 8, layout, tags(1, true));
                    assert_eq!(out, [128, 128, 128, 255].repeat(width * height));
                    // Samples no such depth has.
                    flat([u16::MAX; 3], size, 10, layout, tags(9, false));
                }
            }
        }
    }

    #[test]
    fn short_planes_are_refused() {
        let samples = [128u8; 16];
        let whole = Plane::new(&samples, 4);
        let picture = |y, u, v, size| Picture {
            size,
            depth: 8,
            subsampling: Subsampling::None,
            y,
            u,
            v,
        };
        let run = |p: Picture<'_, u8>| convert(&p, tags(1, true), None, false);
        assert!(run(picture(whole, Some(whole), Some(whole), (4, 4))).is_some());
        assert!(run(picture(whole, Some(whole), Some(whole), (5, 3))).is_none());
        assert!(run(picture(whole, Some(whole), Some(whole), (4, 5))).is_none());
        assert!(run(picture(whole, None, Some(whole), (4, 4))).is_none());
        let short = Plane::new(&samples[..12], 4);
        assert!(run(picture(whole, Some(whole), Some(short), (4, 4))).is_none());
        let no_stride = Plane::new(&samples, 0);
        assert!(run(picture(no_stride, Some(whole), Some(whole), (4, 4))).is_none());
        assert!(run(picture(whole, Some(whole), Some(whole), (0, 4))).is_none());
        assert!(run(picture(whole, Some(whole), Some(whole), (usize::MAX, 2))).is_none());
    }

    /// `cargo test -p cyex-tv-media --release yuv_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement; run in release"]
    fn yuv_speed() {
        const SIDE: usize = 4096;
        let noise = |seed: usize| -> Vec<u8> {
            (0..SIDE * SIDE)
                .map(|i| ((i + seed).wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect()
        };
        let (y, u, v) = (noise(0), noise(7), noise(99));
        for (name, subsampling, primaries, alpha) in [
            ("I420", Subsampling::Both, 1, false),
            ("I444", Subsampling::None, 1, false),
            ("I420 premultiplied", Subsampling::Both, 1, true),
            ("I444 P3", Subsampling::None, 12, false),
        ] {
            let picture = Picture {
                size: (SIDE, SIDE),
                depth: 8,
                subsampling,
                y: Plane::new(&y, SIDE),
                u: Some(Plane::new(&u, SIDE)),
                v: Some(Plane::new(&v, SIDE)),
            };
            let tags = Colour {
                primaries,
                ..tags(1, false)
            };
            let mut best = f64::MAX;
            for _ in 0..7 {
                let mut read = |row: usize, out: &mut [u8]| alpha_row(picture.y, row, 8, true, out);
                let rows: Option<AlphaRows<'_>> = if alpha { Some(&mut read) } else { None };
                let start = std::time::Instant::now();
                std::hint::black_box(convert(&picture, tags, rows, alpha).unwrap());
                best = best.min(start.elapsed().as_secs_f64() * 1e3);
            }
            let megapixels = (SIDE * SIDE) as f64 / 1e6;
            eprintln!("{name}: {:.2} ms per megapixel", best / megapixels);
        }
    }
}
