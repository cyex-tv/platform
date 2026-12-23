//! What an upload is, from its own bytes. The name and the declared type are never used: the
//! answer picks the one reader ffmpeg may use, and anything else is refused.

/// The files taken (ADR 0093).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// MP4 and QuickTime, one family of containers.
    Mov,
    WebM,
    Gif,
    Png,
    AnimatedPng,
    Jpeg,
    WebP,
    AnimatedWebP,
}

/// How much of the start of a file [`sniff`] needs.
pub const HEAD: usize = 64 * 1024;

impl Format {
    /// ffmpeg's name of the reader (`-f`).
    pub fn demuxer(self) -> &'static str {
        match self {
            Self::Mov => "mov",
            Self::WebM => "matroska",
            Self::Gif => "gif",
            Self::Png => "png_pipe",
            Self::AnimatedPng => "apng",
            Self::Jpeg => "jpeg_pipe",
            Self::WebP => "webp_pipe",
            Self::AnimatedWebP => "webp_anim",
        }
    }

    /// The only decoders ffmpeg may use for it, the preferred one of a codec first.
    pub fn decoders(self) -> &'static str {
        match self {
            Self::Mov => "h264,hevc,libdav1d,vp9",
            Self::WebM => "vp8,vp9,libdav1d,libvpx,libvpx-vp9",
            Self::Gif => "gif",
            Self::Png => "png",
            Self::AnimatedPng => "apng",
            Self::Jpeg => "mjpeg",
            Self::WebP => "webp",
            Self::AnimatedWebP => "webp_anim",
        }
    }

    /// Whether it is a video container, not a picture format.
    pub fn is_video(self) -> bool {
        matches!(self, Self::Mov | Self::WebM)
    }

    /// Whether it can hold more than one frame.
    pub fn may_move(self) -> bool {
        !matches!(self, Self::Png | Self::Jpeg | Self::WebP)
    }
}

/// Reads the format from the first [`HEAD`] bytes. `None`: not one we take.
pub fn sniff(head: &[u8]) -> Option<Format> {
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some(Format::Gif);
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(Format::Jpeg);
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(if animated_png(head) {
            Format::AnimatedPng
        } else {
            Format::Png
        });
    }
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        // VP8X has the animation flag; the two simple forms never move.
        let moves = head.get(12..16) == Some(b"VP8X") && head.get(20).is_some_and(|f| f & 2 != 0);
        return Some(if moves {
            Format::AnimatedWebP
        } else {
            Format::WebP
        });
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        // The document type is in the first element; plain Matroska isn't taken.
        let start = &head[..head.len().min(64)];
        return start
            .windows(7)
            .any(|w| w == b"\x42\x82\x84webm")
            .then_some(Format::WebM);
    }
    match head.get(4..8)? {
        b"ftyp" => {
            // The same container holds HEIC and AVIF pictures, and sound.
            const NOT_VIDEO: [&[u8]; 11] = [
                b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis", b"M4A ",
                b"M4B ", b"crx ",
            ];
            let brand = head.get(8..12)?;
            (!NOT_VIDEO.contains(&brand)).then_some(Format::Mov)
        }
        // QuickTime files from before `ftyp`.
        b"moov" | b"mdat" | b"wide" | b"free" | b"skip" => Some(Format::Mov),
        _ => None,
    }
}

/// An `acTL` chunk before the first image data makes a PNG animated.
fn animated_png(head: &[u8]) -> bool {
    let mut at = 8;
    while let Some(chunk) = head.get(at..at + 8) {
        match &chunk[4..] {
            b"acTL" => return true,
            b"IDAT" => return false,
            _ => {}
        }
        let len = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        // Length, name and checksum around the data.
        at = match usize::try_from(len)
            .ok()
            .and_then(|n| at.checked_add(n + 12))
        {
            Some(next) => next,
            None => return false,
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4(brand: &[u8]) -> Vec<u8> {
        [&[0, 0, 0, 24], b"ftyp".as_slice(), brand, &[0; 12]].concat()
    }

    #[test]
    fn formats_are_read_from_the_bytes() {
        assert_eq!(sniff(b"GIF89a......"), Some(Format::Gif));
        assert_eq!(sniff(&[0xff, 0xd8, 0xff, 0xe0]), Some(Format::Jpeg));
        assert_eq!(sniff(&mp4(b"isom")), Some(Format::Mov));
        assert_eq!(sniff(&mp4(b"qt  ")), Some(Format::Mov));
        assert_eq!(sniff(b"\0\0\0\x08wide\0\0\0\0mdat"), Some(Format::Mov));
        let ebml = |doc: &[u8]| [&[0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x82], doc].concat();
        assert_eq!(sniff(&ebml(b"\x84webm")), Some(Format::WebM));
        assert_eq!(sniff(&ebml(b"\x88matroska")), None);
        let webp =
            |chunk: &[u8], flags: u8| [b"RIFF\0\0\0\0WEBP", chunk, &[10, 0, 0, 0, flags]].concat();
        assert_eq!(sniff(&webp(b"VP8X", 2)), Some(Format::AnimatedWebP));
        assert_eq!(sniff(&webp(b"VP8X", 16)), Some(Format::WebP));
        assert_eq!(sniff(&webp(b"VP8 ", 2)), Some(Format::WebP));
    }

    #[test]
    fn a_png_moves_with_an_animation_chunk_before_its_data() {
        let chunk = |name: &[u8], len: usize| {
            [&(len as u32).to_be_bytes(), name, &vec![0; len + 4]].concat()
        };
        let sig = b"\x89PNG\r\n\x1a\n".to_vec();
        let still = [sig.clone(), chunk(b"IHDR", 13), chunk(b"IDAT", 9)].concat();
        let moving = [
            sig.clone(),
            chunk(b"IHDR", 13),
            chunk(b"acTL", 8),
            chunk(b"IDAT", 9),
        ]
        .concat();
        assert_eq!(sniff(&still), Some(Format::Png));
        assert_eq!(sniff(&moving), Some(Format::AnimatedPng));
        // A length that runs off the end is not followed.
        let broken = [sig, vec![0xff; 8]].concat();
        assert_eq!(sniff(&broken), Some(Format::Png));
    }

    #[test]
    fn playlists_text_and_other_files_are_refused() {
        for bytes in [
            b"#EXTM3U\n#EXT-X-TARGETDURATION:10".as_slice(),
            b"ffconcat version 1.0\nfile a.mp4",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"%PDF-1.7 .......",
            b"RIFF\0\0\0\0AVI LIST",
            b"",
            b"abc",
        ] {
            assert_eq!(sniff(bytes), None);
        }
        assert_eq!(sniff(&mp4(b"heic")), None);
        assert_eq!(sniff(&mp4(b"avif")), None);
        assert_eq!(sniff(&mp4(b"M4A ")), None);
    }
}
