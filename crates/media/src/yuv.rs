//! One decoded AV1 picture as RGBA (ADR 0095).
#![allow(dead_code)]

use image::RgbaImage;
use rav1d_safe::Frame;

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
pub(crate) fn to_rgba(
    _colour: &Frame,
    _alpha: Option<&Frame>,
    _stated: Option<Colour>,
    _premultiplied: bool,
) -> Result<RgbaImage, MediaError> {
    Err(MediaError::Unsupported("AVIF isn't read yet."))
}
