//! Reading AVIF uploads, still and animated (ADR 0095): the container through `zenavif-parse`, the
//! AV1 pictures through `rav1d-safe`, both without unsafe code.

use crate::{Canvas, Limits, MediaError, OnFrame};

/// Decodes all of an AVIF under `limits`, a frame at a time, as [`crate::decode_frames`] does.
pub(crate) fn decode(
    _bytes: &[u8],
    _limits: &Limits,
    _on_frame: &mut OnFrame<'_>,
) -> Result<(Canvas, u32), MediaError> {
    Err(MediaError::Unsupported("AVIF isn't read yet."))
}
