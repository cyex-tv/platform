//! Fixture images are made here, in code, so every case is reproducible and none is a binary
//! blob in the repo.

use std::io::Cursor;

use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, ImageFormat, Rgba, RgbaImage};

use super::*;

fn gradient(w: u32, h: u32, shift: u8) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([
            (x * 255 / w.max(1)) as u8,
            (y * 255 / h.max(1)) as u8,
            shift,
            255,
        ])
    })
}

pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    gradient(w, h, 0)
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

pub(crate) fn webp(w: u32, h: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    gradient(w, h, 0)
        .write_to(&mut out, ImageFormat::WebP)
        .unwrap();
    out.into_inner()
}

pub(crate) fn gif(w: u32, h: u32, frames: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        for i in 0..frames {
            enc.encode_frame(Frame::from_parts(
                gradient(w, h, (i * 40) as u8),
                0,
                0,
                Delay::from_numer_denom_ms(50, 1),
            ))
            .unwrap();
        }
    }
    out
}

#[test]
fn a_gif_whose_frames_are_bigger_than_its_canvas_is_refused_before_decoding() {
    // An ordinary one: the headers say what the decoder finds.
    assert_eq!(gif_work(&gif(20, 10, 3)), Some((3, 600)));
    assert_eq!(gif_work(b"GIF89a"), Some((0, 0)));

    // A 16×16 canvas whose frames each claim 65535×65535 pixels.
    let mut bytes = b"GIF89a\x10\0\x10\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    for _ in 0..3 {
        bytes.extend(b"\x21\xf9\x04\0\x05\0\0\0");
        bytes.extend(b"\x2c\0\0\0\0\xff\xff\xff\xff\0\x02\x02\x4c\x01\0");
    }
    bytes.push(0x3b);
    assert_eq!(gif_work(&bytes), Some((3, 3 * 65535 * 65535)));
    let mut frames = 0;
    let result = decode_frames(&bytes, &Limits::default(), &mut |_, _, _| {
        frames += 1;
        Ok(())
    });
    assert!(matches!(result, Err(MediaError::TooLarge(_))), "{result:?}");
    assert_eq!(frames, 0);
}

#[test]
fn a_gif_whose_blocks_do_not_follow_each_other_is_refused_before_decoding() {
    let head = b"GIF89a\x10\0\x10\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    let frame = b"\x2c\0\0\0\0\x10\0\x10\0\0\x02";
    // An empty first data block, with more after it.
    let empty = [&head[..], frame, b"\0\x02\x4c\x01\0\x3b"].concat();
    // A byte that starts no block, between two frames.
    let data = b"\x02\x4c\x01\0";
    let unknown = [&head[..], frame, data, b"\x07", frame, data, b"\x3b"].concat();
    for bytes in [empty, unknown] {
        assert_eq!(gif_work(&bytes), None);
        let mut frames = 0;
        let result = decode_frames(&bytes, &Limits::default(), &mut |_, _, _| {
            frames += 1;
            Ok(())
        });
        assert!(matches!(result, Err(MediaError::Invalid(_))), "{result:?}");
        assert_eq!(frames, 0);
    }
    // One that is only cut short is the decoder's to judge.
    let whole = gif(20, 10, 3);
    assert_eq!(gif_work(&whole[..whole.len() - 1]), Some((3, 600)));
}

pub(crate) fn apng(w: u32, h: u32, frames: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(frames, 0).unwrap();
        let mut writer = enc.write_header().unwrap();
        for i in 0..frames {
            writer
                .write_image_data(gradient(w, h, (i * 40) as u8).as_raw())
                .unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

/// CRC-32 as PNG uses it (ISO-HDLC).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A PNG whose header claims `w`×`h` but carries almost no data: the classic pixel bomb shape.
/// The header's checksum is fixed up, so only the size gives it away.
fn png_header_only(w: u32, h: u32) -> Vec<u8> {
    let mut out = png(1, 1);
    // IHDR: length at 8, type at 12, data at 16 (width, then height), CRC at 29.
    out[16..20].copy_from_slice(&w.to_be_bytes());
    out[20..24].copy_from_slice(&h.to_be_bytes());
    let crc = crc32(&out[12..29]);
    out[29..33].copy_from_slice(&crc.to_be_bytes());
    out
}

#[test]
fn the_crc_helper_matches_png() {
    // The 1×1 fixture's own IHDR checksum, as the encoder wrote it.
    let png = png(1, 1);
    assert_eq!(crc32(&png[12..29]).to_be_bytes(), png[29..33]);
}

fn ok(bytes: &[u8]) -> Probe {
    probe(bytes, &Limits::default()).unwrap()
}

#[test]
fn sniffs_by_content() {
    assert_eq!(sniff(&png(2, 2)), Some(Format::Png));
    assert_eq!(sniff(&gif(2, 2, 1)), Some(Format::Gif));
    assert_eq!(sniff(&webp(2, 2)), Some(Format::Webp));
    assert_eq!(
        sniff(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"),
        Some(Format::Avif)
    );
    assert_eq!(sniff(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), None);
    assert_eq!(sniff(b"\x00\x00\x00\x18ftypmp42"), None);
    // AVIF under a general main brand, and HEIC, which uses the same one.
    let general = |brand: &[u8]| {
        let mut file = b"\x00\x00\x00\x18ftypmif1\x00\x00\x00\x00miaf".to_vec();
        file.extend_from_slice(brand);
        sniff(&file)
    };
    assert_eq!(general(b"avif"), Some(Format::Avif));
    assert_eq!(general(b"avis"), Some(Format::Avif));
    assert_eq!(general(b"heic"), None);
    // Only the brands count, not what comes after them.
    assert_eq!(
        sniff(b"\x00\x00\x00\x14ftypmif1\x00\x00\x00\x00heicavif"),
        None
    );
    assert_eq!(sniff(b""), None);
    assert_eq!(Format::Webp.mime(), "image/webp");
}

#[test]
fn a_static_png() {
    let p = ok(&png(112, 100));
    assert_eq!(
        (p.format, p.width, p.height, p.frames, p.animated),
        (Format::Png, 112, 100, 1, false)
    );
    assert_eq!(p.first_frame.dimensions(), (112, 100));
}

/// A GIF of the given frames, 50 ms each.
fn gif_of(frames: &[RgbaImage]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        for f in frames {
            enc.encode_frame(Frame::from_parts(
                f.clone(),
                0,
                0,
                Delay::from_numer_denom_ms(50, 1),
            ))
            .unwrap();
        }
    }
    out
}

#[test]
fn every_frame_is_hashed_not_only_the_first() {
    let benign = gradient(64, 64, 0);
    let mut blocked = gradient(64, 64, 0);
    image::imageops::flip_horizontal_in_place(&mut blocked);
    assert!(distance(dhash(&benign), dhash(&blocked)) > 20);

    let p = ok(&gif_of(&[benign.clone(), blocked.clone()]));
    assert_eq!(p.frames, 2);
    assert_eq!(p.frame_hashes.len(), 2);
    assert_eq!(p.frame_hashes[0], dhash(&p.first_frame));
    assert!(
        p.frame_hashes
            .iter()
            .any(|h| distance(*h, dhash(&blocked)) <= 4),
        "the second frame's hash must be present"
    );

    // Repeated frames are listed once.
    let p = ok(&gif_of(&[benign.clone(), benign.clone(), benign]));
    assert_eq!(p.frame_hashes.len(), 1);
}

#[test]
fn all_names_covers_every_name_the_encoder_makes() {
    let names = encode::all_names();
    assert_eq!(names.len(), 20);
    assert!(names.contains(&"1x.webp".to_owned()));
    assert!(names.contains(&"8x.webp".to_owned()));
    assert!(names.contains(&"4x_static.avif".to_owned()));
    let out = encode::transcode(&gif(40, 30, 3), &Limits::default()).unwrap();
    for v in out.webp.iter().chain(&out.avif) {
        assert!(names.contains(&v.name), "{} is missing", v.name);
    }
}

#[test]
fn a_colour_profile_over_the_cap_is_left_out_as_the_file_opens() {
    use image::ImageEncoder as _;
    let limits = Limits::emote();
    let cap = usize::try_from(decoder_limits(&limits).max_alloc.unwrap()).unwrap();
    // Zeros pack about a thousand to one, so the size of the file says little.
    for (profile, kept) in [(4096, true), (cap + 1024 * 1024, false)] {
        let mut file = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut file);
        encoder.set_icc_profile(vec![0; profile]).unwrap();
        encoder
            .write_image(
                gradient(32, 32, 0).as_raw(),
                32,
                32,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        assert!(file.len() < 512 * 1024, "{} bytes", file.len());
        let mut decoder = png_decoder(&file, &limits).unwrap();
        let read = decoder.icc_profile().unwrap();
        assert_eq!(read.is_some(), kept, "a profile of {profile} bytes");
        // The picture is fine either way.
        let p = probe(&file, &limits).unwrap();
        assert_eq!((p.width, p.height, p.frames), (32, 32, 1));
    }
}

#[test]
fn an_apng() {
    let p = ok(&apng(32, 32, 4));
    assert_eq!((p.format, p.frames, p.animated), (Format::Png, 4, true));
}

#[test]
fn an_animated_gif_and_a_still_one() {
    let p = ok(&gif(40, 30, 6));
    assert_eq!(
        (p.format, p.width, p.height, p.frames, p.animated),
        (Format::Gif, 40, 30, 6, true)
    );
    let p = ok(&gif(40, 30, 1));
    assert!(!p.animated);
}

#[test]
fn a_static_webp() {
    let p = ok(&webp(64, 48));
    assert_eq!(
        (p.format, p.width, p.height, p.animated),
        (Format::Webp, 64, 48, false)
    );
}

#[test]
fn svg_video_and_heic_are_refused() {
    for bytes in [
        &b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"[..],
        b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00",
        b"\x1aE\xdf\xa3 webm",
        b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00mif1heic",
    ] {
        assert!(matches!(
            probe(bytes, &Limits::default()),
            Err(MediaError::Unsupported(_))
        ));
    }
}

#[test]
fn corrupt_files_are_invalid() {
    let mut broken = png(50, 50);
    let cut = broken.len() / 2;
    broken.truncate(cut);
    assert!(matches!(
        probe(&broken, &Limits::default()),
        Err(MediaError::Invalid(_))
    ));
    assert!(matches!(
        // A 2×2 GIF header, then nothing that decodes.
        probe(
            b"GIF89a\x02\x00\x02\x00\x00\x00\x00garbage!",
            &Limits::default()
        ),
        Err(MediaError::Invalid(_))
    ));
    assert!(matches!(
        probe(b"RIFF\x10\x00\x00\x00WEBPVP8 junk", &Limits::default()),
        Err(MediaError::Invalid(_))
    ));
}

#[test]
fn limits_are_enforced() {
    // Too big a file.
    let limits = Limits {
        max_bytes: 100,
        ..Limits::default()
    };
    assert!(matches!(
        probe(&png(64, 64), &limits),
        Err(MediaError::TooLarge(_))
    ));

    // Too wide, read from the header before decoding.
    assert!(matches!(
        probe(&png(1001, 10), &Limits::default()),
        Err(MediaError::TooLarge(_))
    ));

    // A pixel bomb: a tiny file that claims 50000×50000.
    let bomb = png_header_only(50_000, 50_000);
    assert!(bomb.len() < 200);
    assert!(matches!(
        probe(&bomb, &Limits::default()),
        Err(MediaError::TooLarge(_))
    ));

    // Too many frames, and too much work in total.
    let frames = Limits {
        max_frames: 3,
        ..Limits::default()
    };
    assert!(matches!(
        probe(&gif(8, 8, 4), &frames),
        Err(MediaError::TooLarge(_))
    ));
    let work = Limits {
        max_total_pixels: 1000,
        ..Limits::default()
    };
    assert!(matches!(
        probe(&apng(10, 10, 11), &work),
        Err(MediaError::TooLarge(_))
    ));
    assert!(probe(&apng(10, 10, 10), &work).is_ok());
}

#[test]
fn dhash_sees_near_duplicates() {
    let a = gradient(120, 80, 0);
    let mut b = a.clone();
    b.put_pixel(3, 3, Rgba([0, 0, 0, 255]));
    let mut c = gradient(120, 80, 0);
    image::imageops::flip_horizontal_in_place(&mut c);
    assert_eq!(dhash(&a), dhash(&a));
    assert!(distance(dhash(&a), dhash(&b)) <= 2);
    assert!(distance(dhash(&a), dhash(&c)) > 20);
    assert_eq!(distance(0, u64::MAX), 64);
}

#[test]
fn colours_nobody_sees_do_not_change_the_dhash() {
    // The right half see-through, with a colour of its own under it.
    let half = |under: [u8; 3], alpha: u8| {
        let mut img = gradient(120, 80, 0);
        for (x, y, px) in img.enumerate_pixels_mut() {
            if x >= 60 {
                let stripe = if (x + y) % 16 < 8 { under } else { [0; 3] };
                *px = Rgba([stripe[0], stripe[1], stripe[2], alpha]);
            }
        }
        img
    };
    let plain = dhash(&half([0; 3], 0));
    for under in [[255, 0, 0], [40, 200, 90], [255; 3]] {
        assert_eq!(dhash(&half(under, 0)), plain, "{under:?}");
        assert_eq!(dhash(&half(under, 8)), plain, "{under:?}");
    }
    // What is seen counts as before.
    assert_ne!(dhash(&half([255; 3], 255)), plain);
}

/// The block list has hashes that count the colours under see-through parts.
#[test]
fn a_frame_with_hidden_colours_is_hashed_with_them_too() {
    // The left half see-through, with white under it; and the same colours all seen.
    let mut hidden = gradient(64, 64, 0);
    let mut shown = hidden.clone();
    for (x, y) in (0..32).flat_map(|x| (0..64).map(move |y| (x, y))) {
        hidden.put_pixel(x, y, Rgba([255, 255, 255, 0]));
        shown.put_pixel(x, y, Rgba([255; 4]));
    }
    let mut file = Cursor::new(Vec::new());
    hidden.write_to(&mut file, ImageFormat::Png).unwrap();
    let p = ok(&file.into_inner());
    assert_eq!(p.frame_hashes, [dhash(&hidden), dhash(&shown)]);
    // Nothing hidden: one is enough.
    assert_eq!(ok(&png(64, 64)).frame_hashes.len(), 1);
}

// Encoding (ADR 0012)

mod encoding {
    use image::AnimationDecoder;
    use image::codecs::webp::WebPDecoder;

    use super::*;
    use crate::encode::{Encoded, Kind, Source, Variant, size_for, transcode};

    /// An animated WebP, made with the same encoder the worker uses.
    pub(crate) fn animated_webp(w: u32, h: u32, frames: u32) -> Vec<u8> {
        let mut enc = webp_animation::Encoder::new((w, h)).unwrap();
        for i in 0..frames {
            enc.add_frame(gradient(w, h, (i * 30) as u8).as_raw(), (i * 80) as i32)
                .unwrap();
        }
        enc.finalize((frames * 80) as i32).unwrap().to_vec()
    }

    fn webp_frames(bytes: &[u8]) -> (bool, usize, (u32, u32)) {
        let decoder = WebPDecoder::new(Cursor::new(bytes)).unwrap();
        let animated = decoder.has_animation();
        let dims = decoder.dimensions();
        let count = if animated {
            decoder.into_frames().count()
        } else {
            1
        };
        (animated, count, dims)
    }

    fn is_avif(bytes: &[u8]) -> bool {
        // Still AVIF has the `avif` major brand, animated `avis`.
        bytes.len() > 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis")
    }

    #[test]
    fn sizes_follow_adr_0012() {
        assert_eq!(size_for(112, 112, 1), (32, 32));
        assert_eq!(size_for(112, 112, 2), (64, 64));
        // Never larger than the original.
        assert_eq!(size_for(112, 112, 4), (112, 112));
        assert_eq!(size_for(20, 20, 4), (20, 20));
        // Wide emotes keep their aspect, up to 4:1.
        assert_eq!(size_for(200, 100, 1), (64, 32));
        assert_eq!(size_for(500, 100, 1), (128, 26));
        assert_eq!(size_for(1000, 1, 1), (128, 1));
    }

    #[test]
    fn chat_sizes_are_at_most_128_px_tall_and_8x_needs_a_256_px_original() {
        use crate::encode::{EMOTE_MAX_HEIGHT, Profile};
        assert_eq!(EMOTE_MAX_HEIGHT, 128);
        let p = Profile::EMOTE;
        for (w, h) in [
            (1000, 1000),
            (1000, 999),
            (999, 1000),
            (129, 129),
            (1000, 1),
            (1, 1000),
            (250, 1000),
            (1000, 250),
            (777, 333),
            (256, 256),
            (255, 255),
            (1000, 255),
            (128, 128),
            (40, 40),
        ] {
            let mut steps = p.steps(w, h);
            // The one size past 4x, only from an original at least that tall, never scaled up.
            assert_eq!(steps.len(), if h >= 256 { 5 } else { 4 }, "{w}×{h}");
            if h >= 256 {
                let detail = steps.pop().unwrap();
                assert_eq!((detail.stem.as_str(), detail.scale), ("8x", 8));
                assert_eq!(detail.size.1, 256, "{w}×{h}");
                assert!(detail.size.0 <= w && !detail.required, "{w}×{h}");
            }
            for s in &steps {
                assert!(
                    s.size.1 <= EMOTE_MAX_HEIGHT,
                    "{w}×{h} {}: {:?}",
                    s.stem,
                    s.size
                );
                assert!(
                    s.size.0 <= EMOTE_MAX_HEIGHT * 4,
                    "{w}×{h} {}: {:?}",
                    s.stem,
                    s.size
                );
            }
            // The largest file is 4x: as tall as the box allows, or the original when smaller.
            let largest = steps.iter().map(|s| s.size.1).max().unwrap();
            assert_eq!(steps.last().unwrap().size.1, largest);
        }
        assert_eq!(p.steps(1000, 1000)[3].size, (128, 128));
        assert_eq!(p.steps(250, 1000)[3].size, (32, 128));
        assert_eq!(
            p.steps(40, 40).last().unwrap().size,
            (40, 40),
            "never scaled up"
        );
    }

    #[test]
    fn a_large_upload_makes_a_4x_file_128_px_tall_and_an_8x_file_of_256() {
        let out = transcode(&png(600, 600), &Limits::default()).unwrap();
        let tallest = out.webp.iter().chain(&out.avif).map(|v| v.height).max();
        assert_eq!(tallest, Some(256));
        let eight = out.webp.iter().find(|v| v.name == "8x.webp").unwrap();
        assert_eq!((eight.width, eight.height, eight.scale), (256, 256, 8));
        let four = out.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        assert_eq!((four.width, four.height), (128, 128));
    }

    /// Dark art with a hard edge on a lighter flat ground, large enough to be scaled down.
    fn hard_edge() -> RgbaImage {
        RgbaImage::from_fn(600, 600, |x, y| {
            let ring = (f64::from(x) - 300.0).hypot(f64::from(y) - 300.0);
            if ring > 280.0 {
                Rgba([0, 0, 0, 0])
            } else if (120.0..200.0).contains(&ring) {
                Rgba([40, 40, 40, 255])
            } else {
                Rgba([200, 160, 90, 255])
            }
        })
    }

    #[test]
    fn scaling_down_draws_no_rim_beside_a_hard_edge() {
        for side in [32, 64, 96, 128, 256] {
            let small = Source::new(&hard_edge()).resized((side, side), true);
            for px in small.pixels().filter(|p| p[3] == 255) {
                // Nothing lighter than the ground, nothing darker than the line (1 for rounding).
                for (c, (low, high)) in [(40, 200), (40, 160), (40, 90)].into_iter().enumerate() {
                    assert!(
                        (low - 1..=high + 1).contains(&i32::from(px[c])),
                        "{side}: {px:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn flat_art_is_saved_exactly_and_without_an_avif() {
        let art = RgbaImage::from_fn(300, 300, |x, _| {
            if x < 150 {
                Rgba([20, 90, 255, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        });
        let mut file = Cursor::new(Vec::new());
        art.write_to(&mut file, image::ImageFormat::Png).unwrap();
        let out = transcode(&file.into_inner(), &Limits::default()).unwrap();
        assert_eq!(out.webp.len(), 5);
        assert!(out.avif.is_empty());
        for v in &out.webp {
            assert!(v.bytes.windows(4).any(|w| w == b"VP8L"), "{}", v.name);
            let saved = image::load_from_memory(&v.bytes).unwrap().to_rgba8();
            assert_eq!(saved, Source::new(&art).resized((v.width, v.height), true));
        }
    }

    #[test]
    fn an_animated_webp_upload_is_read() {
        let p = probe(&animated_webp(40, 40, 5), &Limits::default()).unwrap();
        assert_eq!((p.format, p.frames, p.animated), (Format::Webp, 5, true));
    }

    #[test]
    fn a_still_image_gets_webp_at_four_sizes_and_avif_only_where_smaller() {
        let out = transcode(&png(128, 128), &Limits::default()).unwrap();
        assert!(!out.animated);
        let names: Vec<&str> = out
            .webp
            .iter()
            .chain(&out.avif)
            .map(|v| v.name.as_str())
            .collect();
        // A smooth gradient: the WebP is smaller at every size, so no AVIF is kept.
        assert_eq!(names, ["1x.webp", "2x.webp", "3x.webp", "4x.webp"]);
        still_avif_only_where_smaller(&out, "png");
        for (v, side) in out.webp.iter().zip([32, 64, 96, 128]) {
            assert_eq!(
                (v.width, v.height, v.kind, v.is_static),
                (side, side, Kind::Webp, false)
            );
            assert_eq!(
                webp_frames(&v.bytes),
                (false, 1, (side, side)),
                "{}",
                v.name
            );
        }
        for v in &out.avif {
            assert!(is_avif(&v.bytes), "{}", v.name);
            assert!(!v.is_static);
        }
    }

    /// Every still AVIF in `out` (a still picture's files, an animation's first frames) is
    /// smaller than the still WebP of the same size, which is always there.
    fn still_avif_only_where_smaller(out: &Encoded, label: &str) {
        for v in out.avif.iter().filter(|v| v.is_static || !out.animated) {
            assert!(is_avif(&v.bytes), "{label} {}", v.name);
            let twin = v.name.replace(".avif", ".webp");
            let webp = out.webp.iter().find(|w| w.name == twin);
            let webp = webp.unwrap_or_else(|| panic!("{label} {} has no WebP", v.name));
            assert!(v.bytes.len() < webp.bytes.len(), "{label} {}", v.name);
        }
    }

    #[test]
    fn a_detailed_still_gets_avif_at_every_size_where_it_is_smaller() {
        // A rendered 3D picture, the kind of detail AVIF wins on (the site's own logo).
        let detailed = include_bytes!("../../../apps/web/static/home/logo-3d-light.webp");
        let out = transcode(detailed, &Limits::emote_original()).unwrap();
        assert!(!out.animated);
        let names: Vec<&str> = out.avif.iter().map(|v| v.name.as_str()).collect();
        // At 1x the WebP is the smaller one.
        assert_eq!(names, ["2x.avif", "3x.avif", "4x.avif", "8x.avif"]);
        still_avif_only_where_smaller(&out, "logo");
        for (avif, webp) in out.avif.iter().zip(&out.webp[1..]) {
            assert_eq!((avif.width, avif.height), (webp.width, webp.height));
            assert!(!avif.is_static);
        }
    }

    #[test]
    fn a_tiny_picture_has_only_so_many_frames_in_flight() {
        use crate::encode::frames_in_flight;
        for bytes in [0, 20, 100_000] {
            assert_eq!(frames_in_flight(bytes), 256, "{bytes}");
        }
        assert_eq!(frames_in_flight(20_000_000), 3);
        assert_eq!(frames_in_flight(usize::MAX), 1);
    }

    #[test]
    fn a_still_avif_is_kept_only_when_smaller_than_its_webp() {
        use crate::encode::avif_still_pays;
        assert!(avif_still_pays(900, Some(1000)));
        assert!(!avif_still_pays(1000, Some(1000)));
        assert!(!avif_still_pays(1200, Some(1000)));
        assert!(avif_still_pays(1200, None));
        for (label, input) in [
            ("png", png(128, 128)),
            ("gif", gif(64, 48, 6)),
            ("apng", apng(64, 48, 6)),
        ] {
            let out = transcode(&input, &Limits::default()).unwrap();
            still_avif_only_where_smaller(&out, label);
        }
    }

    #[test]
    fn an_animation_stays_animated_and_gets_static_first_frames() {
        for (label, input) in [
            ("gif", gif(64, 48, 6)),
            ("apng", apng(64, 48, 6)),
            ("webp", animated_webp(64, 48, 6)),
        ] {
            let out = transcode(&input, &Limits::default()).unwrap();
            assert!(out.animated, "{label}");
            assert_eq!(out.frames, 6, "{label}");
            let names: Vec<&str> = out.webp.iter().map(|v| v.name.as_str()).collect();
            assert_eq!(
                names,
                [
                    "1x.webp",
                    "2x.webp",
                    "3x.webp",
                    "4x.webp",
                    "1x_static.webp",
                    "2x_static.webp",
                    "3x_static.webp",
                    "4x_static.webp"
                ],
                "{label}"
            );
            // 64×48 is 4:3: 1x is 43×32, and 4x stays at the original size.
            assert_eq!((out.webp[0].width, out.webp[0].height), (43, 32), "{label}");
            assert_eq!((out.webp[3].width, out.webp[3].height), (64, 48), "{label}");
            let (animated, frames, _) = webp_frames(&out.webp[0].bytes);
            assert!(animated, "{label}");
            assert_eq!(frames, 6, "{label}");
            let (animated, _, dims) = webp_frames(&out.webp[4].bytes);
            assert!(!animated, "{label}");
            assert_eq!(dims, (43, 32), "{label}");
            // Still first frames in AVIF only where smaller than the still WebP.
            still_avif_only_where_smaller(&out, label);
            assert!(out.avif.iter().all(|v| is_avif(&v.bytes)), "{label}");
            // Animated AVIF (ADR 0012, amended) sits beside the animated WebP of its size, and
            // only where it is no larger and at least as close to the source.
            let moving: Vec<&Variant> = out.avif.iter().filter(|v| !v.is_static).collect();
            // The smooth APNG and WebP gradients beat their WebP at every size, 43 px wide too; the dithered GIF
            // doesn't, so it keeps WebP only.
            if label != "gif" {
                let names: Vec<&str> = moving.iter().map(|v| v.name.as_str()).collect();
                assert_eq!(
                    names,
                    ["1x.avif", "2x.avif", "3x.avif", "4x.avif"],
                    "{label}"
                );
            }
            for v in moving {
                assert_eq!(&v.bytes[8..12], b"avis", "{label} {}", v.name);
                let stem = v.name.trim_end_matches(".avif");
                let webp = out
                    .webp
                    .iter()
                    .find(|w| w.name == format!("{stem}.webp"))
                    .unwrap();
                assert!(v.bytes.len() <= webp.bytes.len(), "{label} {}", v.name);
                assert_eq!(
                    (v.width, v.height, v.scale),
                    (webp.width, webp.height, webp.scale)
                );
            }
        }
    }

    #[test]
    fn transcoding_keeps_the_upload_limits() {
        let work = Limits {
            max_total_pixels: 1000,
            ..Limits::default()
        };
        assert!(matches!(
            transcode(&gif(20, 20, 4), &work),
            Err(MediaError::TooLarge(_))
        ));
    }

    #[test]
    fn badge_and_paint_profiles() {
        use crate::encode::{Profile, transcode_with};
        let b = Profile::BADGE;
        assert_eq!(b.size_for(72, 72, 1), (18, 18));
        assert_eq!(b.size_for(72, 72, 2), (36, 36));
        assert_eq!(b.size_for(72, 72, 4), (72, 72));
        // Square boxes: a wide picture fits the width.
        assert_eq!(b.size_for(144, 72, 1), (18, 9));
        // Six sizes and the original, each as WebP, AVIF and their still forms.
        assert_eq!(b.all_names().len(), 28);
        assert_eq!(
            b.stems(),
            ["1x", "2x", "4x", "128", "256", "512", "original"]
        );
        assert!(!b.all_names().contains(&"3x.webp".to_owned()));
        assert!(b.all_names().contains(&"512_static.avif".to_owned()));
        let p = Profile::PAINT;
        assert_eq!(p.size_for(512, 256, 1), (128, 64));
        assert_eq!(p.size_for(1000, 100, 1), (512, 51));
        // 1x, 2x, 4x and 512, each as WebP, AVIF and their still forms.
        assert_eq!(p.all_names().len(), 16);
        assert_eq!(p.stems(), ["1x", "2x", "4x", "512"]);
        // The 512 px size is 512 tall (8:1 at most), never above the original.
        assert_eq!(p.steps(4096, 512)[3].size, (4096, 512));
        assert_eq!(p.steps(1000, 100)[3].size, (1000, 100));
        assert_eq!(p.steps(3000, 600)[3].size, (2560, 512));
        // A paint made before 512 px lacks it.
        assert!(!p.is_complete(["1x.webp", "2x.webp", "4x.webp"]));
        assert!(p.is_complete(["1x.webp", "2x.webp", "4x.webp", "512_static.webp"]));

        let still = transcode_with(&png(96, 96), &Limits::badge(), &b).unwrap();
        let sizes: Vec<_> = still
            .webp
            .iter()
            .map(|v| (v.name.as_str(), v.scale, v.width, v.height))
            .collect();
        assert_eq!(
            sizes,
            [
                ("1x.webp", 1, 18, 18),
                ("2x.webp", 2, 36, 36),
                ("4x.webp", 4, 72, 72),
                ("128.webp", 7, 128, 128),
                ("256.webp", 14, 256, 256),
                ("512.webp", 28, 512, 512),
                // 96 px stays 96 px: not scaled to the 512 master.
                ("original.webp", 5, 96, 96)
            ]
        );
        still_avif_only_where_smaller(&still, "badge");
        assert!(still.avif.iter().all(|v| is_avif(&v.bytes)));
        let (_, _, dims) = webp_frames(&still.webp[5].bytes);
        assert_eq!(dims, (512, 512));

        let moving = transcode_with(&gif(80, 80, 3), &Limits::badge(), &b).unwrap();
        assert!(moving.animated);
        // Animated WebP at each size (all within their caps), plus still WebP and AVIF.
        let names: Vec<_> = moving.webp.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "1x.webp",
                "2x.webp",
                "4x.webp",
                "128.webp",
                "256.webp",
                "512.webp",
                "original.webp",
                "1x_static.webp",
                "2x_static.webp",
                "4x_static.webp",
                "128_static.webp",
                "256_static.webp",
                "512_static.webp",
                "original_static.webp"
            ]
        );
        // Still AVIF only where smaller than the still WebP; animated AVIF only where it beats
        // the animated WebP (ADR 0012, amended), never for the original (kept lossless).
        still_avif_only_where_smaller(&moving, "animated badge");
        for v in moving.avif.iter().filter(|v| !v.is_static) {
            assert_ne!(v.name, "original.avif");
            let webp = moving
                .webp
                .iter()
                .find(|w| w.name == v.name.replace(".avif", ".webp"))
                .unwrap();
            assert!(v.bytes.len() <= webp.bytes.len(), "{}", v.name);
        }
        let (animated, frames, dims) = webp_frames(&moving.webp[0].bytes);
        assert!(animated);
        assert_eq!((frames, dims), (3, (18, 18)));
        let (animated, frames, dims) = webp_frames(&moving.webp[5].bytes);
        assert!(animated);
        assert_eq!((frames, dims), (3, (512, 512)));
        // The original keeps every frame at 80 px.
        let (animated, frames, dims) = webp_frames(&moving.webp[6].bytes);
        assert!(animated);
        assert_eq!((frames, dims), (3, (80, 80)));
        for v in moving.webp.iter().chain(&moving.avif) {
            assert!(b.all_names().contains(&v.name), "{}", v.name);
        }
    }

    #[test]
    fn badges_come_from_one_512_px_master() {
        use crate::encode::{Profile, transcode_with};
        let b = Profile::BADGE;
        assert_eq!(b.master_size(72, 72), Some((512, 512)));
        assert_eq!(b.master_size(2048, 2048), Some((512, 512)));
        assert_eq!(Profile::EMOTE.master_size(72, 72), None);
        let sizes = |bytes: &[u8]| -> Vec<(u32, u32)> {
            transcode_with(bytes, &Limits::badge(), &b)
                .unwrap()
                .webp
                .iter()
                .filter(|v| v.name != "original.webp")
                .map(|v| (v.width, v.height))
                .collect()
        };
        let ladder = [
            (18, 18),
            (36, 36),
            (72, 72),
            (128, 128),
            (256, 256),
            (512, 512),
        ];
        // The smallest upload is scaled up, a bigger one down: the same ladder either way.
        assert_eq!(sizes(&png(72, 72)), ladder);
        assert_eq!(sizes(&png(1024, 1024)), ladder);
        // Emotes still never grow past the original.
        assert_eq!(size_for(20, 20, 4), (20, 20));
    }

    #[test]
    fn a_badge_original_is_kept_at_its_size_up_to_512() {
        use crate::encode::{Profile, transcode_with};
        let b = Profile::BADGE;
        let original = |bytes: &[u8]| {
            let made = transcode_with(bytes, &Limits::badge(), &b).unwrap();
            let v = made
                .webp
                .iter()
                .find(|v| v.name == "original.webp")
                .unwrap();
            let (_, _, dims) = webp_frames(&v.bytes);
            assert_eq!(dims, (v.width, v.height));
            // The ladder is still all there.
            let ladder: Vec<_> = made
                .webp
                .iter()
                .filter(|v| v.name != "original.webp")
                .map(|v| v.width)
                .collect();
            assert_eq!(ladder, [18, 36, 72, 128, 256, 512]);
            dims
        };
        // Up to 512 it is as uploaded: 512 stays 512, 300 is not scaled up to the master.
        assert_eq!(original(&png(512, 512)), (512, 512));
        assert_eq!(original(&png(300, 300)), (300, 300));
        assert_eq!(original(&png(72, 72)), (72, 72));
        // Over 512 it is scaled down to 512, the only downscale.
        assert_eq!(original(&png(1024, 1024)), (512, 512));
        assert_eq!(b.steps(2048, 2048).last().unwrap().size, (512, 512));
    }

    #[test]
    fn a_badge_original_is_lossless() {
        use crate::encode::{Profile, transcode_with};
        let made = transcode_with(&png(64, 64), &Limits::badge(), &Profile::BADGE).unwrap();
        let v = made
            .webp
            .iter()
            .find(|v| v.name == "original.webp")
            .unwrap();
        let decoded = image::load_from_memory_with_format(&v.bytes, image::ImageFormat::WebP)
            .unwrap()
            .to_rgba8();
        let source = image::load_from_memory(&png(64, 64)).unwrap().to_rgba8();
        assert_eq!(decoded.as_raw(), source.as_raw());
    }

    #[test]
    fn animated_badges_keep_to_their_caps() {
        use crate::encode::{
            BADGE_MAX_ANIMATED_CHAT_BYTES, Large, Profile, check_animated_scales, transcode_with,
        };
        assert_eq!(BADGE_MAX_ANIMATED_CHAT_BYTES, 512 * 1024);
        let caps: Vec<_> = Profile::BADGE
            .large
            .iter()
            .map(|l| (l.px, l.max_animated_bytes))
            .collect();
        assert_eq!(
            caps,
            [(128, 1 << 20), (256, 2 << 20), (512, 4 << 20)],
            "1, 2 and 4 MB"
        );
        let file = gif(80, 80, 3);
        assert!(check_animated_scales(&file, &Limits::badge(), &Profile::BADGE).is_ok());

        // A chat size over its cap fails the picture, in the upload check and in the job.
        let tight = Profile {
            max_animated_scale_bytes: Some(64),
            ..Profile::BADGE
        };
        let Err(MediaError::TooLarge(message)) =
            check_animated_scales(&file, &Limits::badge(), &tight)
        else {
            panic!("over the chat cap is refused");
        };
        assert!(message.contains("at 72 px"), "{message}");
        // Every pass is tried before the refusal; without animated AVIF, to keep it quick.
        assert!(matches!(
            crate::encode::transcode_with_avif_budget(&file, &Limits::badge(), &tight, 0),
            Err(MediaError::TooLarge(_))
        ));
        // A still picture has nothing to animate.
        assert!(check_animated_scales(&png(96, 96), &Limits::badge(), &tight).is_ok());

        // A large size over its cap keeps only its still frame.
        const HEAVY: [Large; 3] = [
            Large {
                px: 128,
                max_animated_bytes: 1 << 20,
            },
            Large {
                px: 256,
                max_animated_bytes: 64,
            },
            Large {
                px: 512,
                max_animated_bytes: 64,
            },
        ];
        let heavy = Profile {
            large: &HEAVY,
            ..Profile::BADGE
        };
        let out = transcode_with(&file, &Limits::badge(), &heavy).unwrap();
        let names: Vec<_> = out.webp.iter().map(|v| v.name.as_str()).collect();
        assert!(names.contains(&"128.webp"));
        assert!(!names.contains(&"256.webp") && !names.contains(&"512.webp"));
        assert!(names.contains(&"256_static.webp") && names.contains(&"512_static.webp"));
        assert!(heavy.is_complete(names.iter().copied()));
    }

    /// Frames that share nothing, so every one costs bytes (GIF: at most 256 colours).
    fn noise_gif(side: u32, frames: u32, delay_ms: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..frames {
                let img = RgbaImage::from_fn(side, side, |x, y| {
                    let mut n = x.wrapping_mul(73_856_093)
                        ^ y.wrapping_mul(19_349_663)
                        ^ i.wrapping_mul(83_492_791);
                    n ^= n >> 13;
                    n = n.wrapping_mul(0x5bd1_e995);
                    let b = n.to_le_bytes();
                    Rgba([b[0], b[1], b[2], 255])
                });
                enc.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(delay_ms, 1),
                ))
                .unwrap();
            }
        }
        out
    }

    /// An animated WebP's frame count and how long one loop runs, in ms.
    fn webp_timing(bytes: &[u8]) -> (usize, u32) {
        let frames: Vec<_> = WebPDecoder::new(Cursor::new(bytes))
            .unwrap()
            .into_frames()
            .map(|f| {
                let (n, d) = f.unwrap().delay().numer_denom_ms();
                n / d
            })
            .collect();
        (frames.len(), frames.iter().sum())
    }

    #[test]
    fn small_sizes_are_light_and_large_ones_keep_every_frame() {
        use crate::encode::{LIGHT_UP_TO, Profile};
        assert_eq!(LIGHT_UP_TO, 128);
        let light =
            |p: &Profile, w, h| -> Vec<bool> { p.steps(w, h).iter().map(|s| s.light).collect() };
        // Badges: 18, 36, 72 and 128 are light; 256, 512 and the original keep every frame.
        assert_eq!(
            light(&Profile::BADGE, 512, 512),
            [true, true, true, true, false, false, false]
        );
        // Paints: 64 and 128 px tall are light, 256 and 512 aren't.
        assert_eq!(
            light(&Profile::PAINT, 4096, 512),
            [true, true, false, false]
        );
        // Emotes and profile pictures are untouched.
        assert!(light(&Profile::EMOTE, 128, 128).iter().all(|l| !l));
        assert!(light(&Profile::AVATAR, 256, 256).iter().all(|l| !l));
    }

    /// The badge ladder cut down for speed (the debug build in CI): a 256 px master, 18, 36 and 72
    /// px, one 256 px size and the original, no animated AVIF. The rules under test are the same.
    const QUICK_LARGE: [crate::encode::Large; 1] = [crate::encode::Large {
        px: 256,
        max_animated_bytes: 2 << 20,
    }];

    fn quick(cap: usize) -> crate::encode::Profile {
        crate::encode::Profile {
            master: Some(256),
            large: &QUICK_LARGE,
            max_animated_scale_bytes: Some(cap),
            ..crate::encode::Profile::BADGE
        }
    }

    fn quick_transcode(
        file: &[u8],
        profile: &crate::encode::Profile,
    ) -> Result<crate::encode::Encoded, MediaError> {
        crate::encode::transcode_with_avif_budget(file, &Limits::badge(), profile, 0)
    }

    #[test]
    fn a_light_size_plays_at_25_fps_with_the_same_timing() {
        // 20 frames of 20 ms: 400 ms at 50 fps.
        let file = gif_with_delay(72, 72, 20, 20);
        let made = quick_transcode(&file, &quick(512 * 1024)).unwrap();
        let timing = |name: &str| {
            let v = made.webp.iter().find(|v| v.name == name).unwrap();
            webp_timing(&v.bytes)
        };
        for name in ["1x.webp", "2x.webp", "4x.webp"] {
            assert_eq!(timing(name), (10, 400), "{name}");
        }
        for name in ["256.webp", "original.webp"] {
            assert_eq!(timing(name), (20, 400), "{name}");
        }
        // Slower than 25 fps already: every frame stays.
        let slow = noise_gif(72, 6, 100);
        let made = quick_transcode(&slow, &quick(512 * 1024)).unwrap();
        let v = made.webp.iter().find(|v| v.name == "1x.webp").unwrap();
        assert_eq!(webp_timing(&v.bytes), (6, 600));
    }

    #[test]
    fn a_chat_size_over_its_cap_is_fitted_at_20_fps_before_it_is_refused() {
        use crate::encode::check_animated_scales;
        let file = noise_gif(72, 20, 20);
        let free = quick_transcode(&file, &quick(512 * 1024)).unwrap();
        let at_25 = free.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        assert_eq!(webp_timing(&at_25.bytes), (10, 400));
        // One byte under what 25 fps takes: the upload is taken, at 20 fps, timing kept.
        let tight = quick(at_25.bytes.len() - 1);
        assert!(check_animated_scales(&file, &Limits::badge(), &tight).is_ok());
        let fitted = quick_transcode(&file, &tight).unwrap();
        let v = fitted.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        assert!(v.bytes.len() < at_25.bytes.len());
        assert_eq!(webp_timing(&v.bytes), (8, 400));
        // The upload's own size doesn't change.
        let own = fitted
            .webp
            .iter()
            .find(|v| v.name == "original.webp")
            .unwrap();
        assert_eq!(webp_timing(&own.bytes), (20, 400));
        // Nothing fits a cap this small: refused, saying what was tried.
        let Err(MediaError::TooLarge(message)) = quick_transcode(&file, &quick(64)) else {
            panic!("refused");
        };
        assert!(message.contains("even at 20 fps"), "{message}");
    }

    #[test]
    fn the_sizes_made_side_by_side_come_out_the_same_every_time() {
        // Every size on its own thread, the frames decoded ahead: the WebP files don't depend on
        // which thread got there first.
        let file = noise_gif(72, 20, 20);
        let names = |e: &crate::encode::Encoded| -> Vec<(String, Vec<u8>)> {
            e.webp
                .iter()
                .map(|v| (v.name.clone(), v.bytes.clone()))
                .collect()
        };
        let once = quick_transcode(&file, &quick(512 * 1024)).unwrap();
        let again = quick_transcode(&file, &quick(512 * 1024)).unwrap();
        assert_eq!(names(&once), names(&again));
    }

    /// FNV-1a of a file's bytes.
    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// Every file of three pictures, by name and hash.
    fn golden_files() -> Vec<String> {
        let digest = |out: &Encoded| -> Vec<String> {
            out.webp
                .iter()
                .chain(&out.avif)
                .map(|v| format!("{} {:016x}", v.name, fnv(&v.bytes)))
                .collect()
        };
        let mut files = Vec::new();
        // An animated badge: light and full-rate sizes, the master and the original.
        let badge = quick_transcode(&noise_gif(72, 20, 20), &quick(512 * 1024)).unwrap();
        files.extend(digest(&badge).into_iter().map(|f| format!("badge {f}")));
        // A still badge.
        let still = quick_transcode(&png(40, 40), &quick(512 * 1024)).unwrap();
        files.extend(digest(&still).into_iter().map(|f| format!("still {f}")));
        // An animated emote, with its animated AVIF.
        let emote = transcode(&noise_gif(32, 6, 40), &Limits::default()).unwrap();
        files.extend(digest(&emote).into_iter().map(|f| format!("emote {f}")));
        files
    }

    #[test]
    fn the_files_are_byte_for_byte_what_they_were_made_one_size_at_a_time() {
        // Made by the code that made every size in turn on one thread (before the sizes ran side
        // by side): the same names in the same order, the same bytes. A file whose bytes differ
        // between platforms (libwebp picks other SIMD paths on Linux) lists each, split by `|`:
        // the Windows value first, then the Linux one.
        const MADE_IN_TURN: [&str; 28] = [
            "badge 1x.webp c68e6f3e836a818c",
            "badge 2x.webp e447a14707b3c2a8",
            "badge 4x.webp 6a102be6de956b0e",
            "badge 256.webp 79233e80b570e3d6|a6bf799f872217a7",
            "badge original.webp ed1bb1a34e6a13e4",
            "badge 1x_static.webp 4b5d5a399bcc6d55",
            "badge 2x_static.webp 4bcd6eb7d9276b3c",
            "badge 4x_static.webp d8a839858a2ca620",
            "badge 256_static.webp 4dba4d6e239963cf",
            "badge original_static.webp 7b97e2e49225362b",
            "badge 256_static.avif fd24034539d37ac4",
            "still 1x.webp 16484808063077a3",
            "still 2x.webp 61811fbf4fb46338",
            "still 4x.webp e51608ccb85f3dce",
            "still 256.webp ead719b84d0bfe11",
            "still original.webp d68db905d787dc34",
            "emote 1x.webp 6bc5a7afc5773534",
            "emote 2x.webp 6bc5a7afc5773534",
            "emote 3x.webp 6bc5a7afc5773534",
            "emote 4x.webp 6bc5a7afc5773534",
            "emote 1x_static.webp c9b55b0667e0ff8f",
            "emote 2x_static.webp c9b55b0667e0ff8f",
            "emote 3x_static.webp c9b55b0667e0ff8f",
            "emote 4x_static.webp c9b55b0667e0ff8f",
            "emote 1x.avif 1b1a633fddbc89c3",
            "emote 2x.avif 1b1a633fddbc89c3",
            "emote 3x.avif 1b1a633fddbc89c3",
            "emote 4x.avif 1b1a633fddbc89c3",
        ];
        let got = golden_files();
        let same = got.len() == MADE_IN_TURN.len()
            && got.iter().zip(MADE_IN_TURN).all(|(file, want)| {
                let (name, hashes) = want.rsplit_once(' ').unwrap();
                file.rsplit_once(' ')
                    .is_some_and(|(n, h)| n == name && hashes.split('|').any(|w| w == h))
            });
        assert!(same, "{got:#?}");
    }

    /// `run` on this thread as if the machine had `cores` cores.
    fn with_cores<T>(cores: usize, run: impl FnOnce() -> T) -> T {
        use crate::encode::hooks::CORES;
        CORES.with(|n| n.set(Some(cores)));
        let out = run();
        CORES.with(|n| n.set(None));
        out
    }

    #[test]
    fn the_files_are_the_same_on_any_number_of_cores() {
        // The cores change how many threads work and how a 256 px animated AVIF's tiles are
        // shared out, never a byte: a 256 px animated AVIF is cut into 4 tiles on one core as on
        // sixteen.
        let file = apng(256, 256, 6);
        let make = || {
            let out = crate::encode::transcode_with_avif_budget(
                &file,
                &Limits::badge(),
                &quick(4 * 1024 * 1024),
                crate::encode::ANIMATED_AVIF_MAX_PIXELS,
            )
            .unwrap();
            out.webp
                .iter()
                .chain(&out.avif)
                .map(|v| (v.name.clone(), fnv(&v.bytes)))
                .collect::<Vec<_>>()
        };
        let many = with_cores(16, make);
        assert!(many.iter().any(|(n, _)| n == "256.avif"), "{many:?}");
        assert_eq!(with_cores(1, make), many);
        // And the pinned files too.
        assert_eq!(with_cores(1, golden_files), golden_files());
    }

    /// Passes made on this thread by `run`.
    fn passes_of<T>(run: impl FnOnce() -> T) -> (T, u32) {
        use crate::encode::hooks::PASSES;
        PASSES.with(|n| n.set(0));
        let out = run();
        (out, PASSES.with(std::cell::Cell::get))
    }

    /// `run` with the first pass not looking ahead: every pass made in turn, as before.
    fn without_look_ahead<T>(run: impl FnOnce() -> T) -> T {
        use crate::encode::hooks::LOOK_AHEAD;
        LOOK_AHEAD.with(|on| on.set(false));
        let out = run();
        LOOK_AHEAD.with(|on| on.set(true));
        out
    }

    #[test]
    fn a_pass_known_to_be_over_is_skipped_with_the_same_answer() {
        use crate::encode::check_animated_scales;
        let file = noise_gif(72, 20, 20);
        let refuse = || quick_transcode(&file, &quick(64));
        // Over at every pass: the first pass's copies of the chat sizes say so, and the two later
        // passes aren't made. The refusal is word for word the one the passes made in turn give.
        let (ahead, made) = passes_of(refuse);
        let (in_turn, made_in_turn) = passes_of(|| without_look_ahead(refuse));
        assert_eq!((made, made_in_turn), (1, 3));
        let Err(MediaError::TooLarge(message)) = &ahead else {
            panic!("refused: {ahead:?}");
        };
        assert_eq!(ahead.as_ref().err(), in_turn.as_ref().err());
        assert!(message.contains("even at 20 fps"), "{message}");
        assert!(message.contains("KB at 18 px"), "{message}");

        // Fitting only at 20 fps: the files are the ones the passes made in turn give.
        let free = quick_transcode(&file, &quick(512 * 1024)).unwrap();
        let at_25 = free.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        let tight = quick(at_25.bytes.len() - 1);
        let names = |e: &Encoded| -> Vec<(String, Vec<u8>)> {
            e.webp
                .iter()
                .chain(&e.avif)
                .map(|v| (v.name.clone(), v.bytes.clone()))
                .collect()
        };
        let fitted = quick_transcode(&file, &tight).unwrap();
        let fitted_in_turn = without_look_ahead(|| quick_transcode(&file, &tight)).unwrap();
        assert_eq!(names(&fitted), names(&fitted_in_turn));

        // The upload check makes one size, and looks ahead from its second pass.
        let (checked, made) =
            passes_of(|| check_animated_scales(&file, &Limits::badge(), &quick(64)));
        let (checked_in_turn, made_in_turn) = passes_of(|| {
            without_look_ahead(|| check_animated_scales(&file, &Limits::badge(), &quick(64)))
        });
        assert_eq!((made, made_in_turn), (2, 3));
        assert_eq!(checked, checked_in_turn);
        let Err(MediaError::TooLarge(checked)) = checked else {
            panic!("refused at upload");
        };
        assert!(checked.contains("KB at 72 px"), "{checked}");
    }

    #[test]
    fn a_size_that_fails_mid_way_stops_the_pass_with_its_error() {
        use crate::encode::hooks::FAIL_AT;
        let file = noise_gif(72, 20, 20);
        // The third size (72 px) fails at its fifth frame.
        FAIL_AT.with(|f| f.set(Some((2, 4))));
        let out = quick_transcode(&file, &quick(512 * 1024));
        FAIL_AT.with(|f| f.set(None));
        let Err(MediaError::Encode(message)) = out else {
            panic!("failed: {out:?}");
        };
        assert!(message.contains("on purpose"), "{message}");
        // Nothing is left over: the next run makes every file.
        assert!(quick_transcode(&file, &quick(512 * 1024)).is_ok());
    }

    #[test]
    fn a_cancel_inside_the_pass_stops_it() {
        use std::sync::atomic::AtomicBool;

        use crate::encode::hooks::CANCEL_AT;
        use crate::encode::{Profile, transcode_cancellable};
        let file = noise_gif(72, 20, 20);
        // Chat sizes only, so the debug build stays quick.
        let profile = Profile {
            master: Some(72),
            large: &[],
            original: None,
            ..Profile::BADGE
        };
        // Mid-way through the frames, and on the last one (caught after the frames, before the
        // AVIF and the still files are finished).
        for at in [3, 19] {
            CANCEL_AT.with(|c| c.set(Some(at)));
            let flag = AtomicBool::new(false);
            let out = transcode_cancellable(&file, &Limits::badge(), &profile, &flag);
            CANCEL_AT.with(|c| c.set(None));
            assert!(
                matches!(out, Err(MediaError::Cancelled)),
                "at {at}: {out:?}"
            );
        }
    }

    #[test]
    fn a_picture_made_before_the_ladder_is_not_complete() {
        use crate::encode::Profile;
        let b = Profile::BADGE;
        let old = [
            "1x.webp", "2x.webp", "4x.webp", "1x.avif", "2x.avif", "4x.avif",
        ];
        assert!(!b.is_complete(old));
        let new = [
            "1x.webp", "2x.webp", "4x.webp", "128.webp", "256.webp", "512.webp",
        ];
        // A ladder without the original lacks it (made again).
        assert!(!b.is_complete(new));
        let new = [
            "1x.webp",
            "2x.webp",
            "4x.webp",
            "128.webp",
            "256.webp",
            "512.webp",
            "original.webp",
        ];
        assert!(b.is_complete(new));
        let animated = [
            "1x.webp",
            "2x.webp",
            "4x.webp",
            "128.webp",
            "256_static.webp",
            "512_static.webp",
            "original_static.webp",
        ];
        assert!(b.is_complete(animated));
        // An emote's four scales are all it must have: 8x depends on its original.
        assert!(Profile::EMOTE.is_complete(["1x.webp", "2x.webp", "3x.webp", "4x.webp"]));
    }
}

/// A valid PNG of `w`×`h` padded to `total` bytes with a private ancillary chunk after IHDR, so a
/// file can be big without being a big picture (decoders skip unknown ancillary chunks).
pub(crate) fn padded_png(w: u32, h: u32, total: usize) -> Vec<u8> {
    let small = png(w, h);
    // Signature (8) and IHDR (25) come first; the padding chunk has 12 bytes of framing.
    let data_len = total.saturating_sub(small.len() + 12);
    let mut chunk = Vec::with_capacity(data_len + 12);
    chunk.extend_from_slice(&u32::try_from(data_len).unwrap().to_be_bytes());
    chunk.extend_from_slice(b"prVt");
    chunk.resize(8 + data_len, 0x5a);
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    let mut out = small[..33].to_vec();
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&small[33..]);
    assert_eq!(out.len(), total);
    out
}

pub(crate) fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(gradient(w, h, 0))
        .to_rgb8()
        .write_to(&mut out, ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

#[test]
fn a_jpeg_is_a_still_image() {
    let file = jpeg(96, 64);
    assert_eq!(sniff(&file), Some(Format::Jpeg));
    assert_eq!(Format::Jpeg.mime(), "image/jpeg");
    let p = ok(&file);
    assert_eq!(
        (p.format, p.width, p.height, p.frames, p.animated),
        (Format::Jpeg, 96, 64, 1, false)
    );
    // Its files are made like any still: WebP and AVIF at every scale.
    let made = encode::transcode(&file, &Limits::emote()).unwrap();
    assert!(!made.animated);
    assert!(!made.webp.is_empty());
    // A JPEG cut short doesn't decode.
    let mut cut = jpeg(96, 64);
    cut.truncate(cut.len() / 3);
    assert!(matches!(
        probe(&cut, &Limits::default()),
        Err(MediaError::Invalid(_))
    ));
}

#[test]
fn emote_rules_are_fixed_and_one_place_holds_them() {
    assert_eq!(EmoteRules::MAX_BYTES, 8 * 1024 * 1024);
    assert_eq!(EmoteRules::MAX_SIDE, 1000);
    assert_eq!(EmoteRules::MAX_FRAMES, 1000);
    assert_eq!(EmoteRules::MAX_FPS, 50);
    assert_eq!(EmoteRules::MIN_FRAME_MS, 20);
    assert_eq!(EmoteRules::MAX_ASPECT, 4);
    let l = Limits::emote();
    assert_eq!(l, EmoteRules::limits());
    assert_eq!(l.max_bytes, 8 * 1024 * 1024);
    assert_eq!((l.max_side, l.max_frames), (1000, 1000));
    // No hidden rule: the work cap is exactly 1000 x 1000 px x 1000 frames.
    assert_eq!(l.max_total_pixels, 1_000_000_000);
    assert_eq!(l.max_duration_ms, 30_000);
    assert_eq!(l.max_aspect, Some(4));
    assert_eq!(MIN_DELAY_MS, EmoteRules::MIN_FRAME_MS);
    assert_eq!(Limits::default().max_bytes, 5 * 1024 * 1024);
}

#[test]
fn the_4_to_1_rule_is_the_uploads_and_an_original_is_made_again_at_any_shape() {
    // A 6:1 picture: a new upload is refused under the emote rules ...
    let wide = png(600, 100);
    assert!(matches!(
        probe(&wide, &Limits::emote()),
        Err(MediaError::BadShape(_))
    ));
    assert!(encode::transcode(&wide, &Limits::emote()).is_err());
    // ... and an original already stored is transcoded, fitted in the 4:1 box as before.
    let l = Limits::emote_original();
    assert_eq!((l.max_aspect, l.max_tall), (None, None));
    let made = encode::transcode(&wide, &l).expect("a 6:1 original makes its files again");
    assert!(!made.webp.is_empty());
    assert_eq!(encode::size_for(600, 100, 4), (512, 85));
    // Every other rule is the emote rules.
    assert_eq!(
        Limits {
            max_aspect: Some(4),
            max_tall: Some(EmoteRules::MAX_TALL),
            max_duration_ms: EmoteRules::MAX_DURATION_MS,
            ..l
        },
        Limits::emote()
    );
    assert!(matches!(
        probe(&png(1001, 10), &l),
        Err(MediaError::TooLarge(_))
    ));
}

#[test]
fn a_new_emote_runs_for_at_most_30_seconds_and_an_old_one_is_made_again_whatever_its_length() {
    let fits = gif_with_delay(8, 8, 3, 10_000);
    let over = gif_with_delay(8, 8, 4, 10_000);
    assert!(probe(&fits, &Limits::emote()).is_ok());
    let Err(MediaError::TooLarge(message)) = probe(&over, &Limits::emote()) else {
        panic!("40 seconds is refused");
    };
    assert_eq!(
        message,
        "Animation exceeds the maximum duration of 30 seconds."
    );
    assert!(probe(&over, &Limits::emote_original()).is_ok());
}

#[test]
fn an_emote_file_is_at_most_8_mb() {
    let six = padded_png(64, 64, 6 * 1024 * 1024);
    // Over the default (cosmetics), inside an emote's limit, and it decodes.
    assert!(matches!(
        probe(&six, &Limits::default()),
        Err(MediaError::TooLarge(_))
    ));
    let p = probe(&six, &Limits::emote()).unwrap();
    assert_eq!((p.format, p.width, p.height), (Format::Png, 64, 64));
    let exactly = padded_png(64, 64, EmoteRules::MAX_BYTES);
    assert!(probe(&exactly, &Limits::emote()).is_ok());
    let over = padded_png(64, 64, EmoteRules::MAX_BYTES + 1);
    let Err(MediaError::TooLarge(message)) = probe(&over, &Limits::emote()) else {
        panic!("an 8 MB + 1 byte file is refused");
    };
    assert_eq!(message, "File exceeds the 8 MB upload limit.");
}

#[test]
fn an_emote_side_is_at_most_1000_px() {
    let l = Limits::emote();
    assert!(probe(&png(1000, 1000), &l).is_ok());
    // A 1:3 picture at the full side is fine.
    assert!(probe(&png(334, 1000), &l).is_ok());
    for (w, h) in [(1001, 1000), (1000, 1001), (1001, 1001)] {
        let Err(MediaError::TooLarge(message)) = probe(&png(w, h), &l) else {
            panic!("{w}x{h} is refused");
        };
        assert!(message.contains("1000×1000 px"), "{message}");
    }
}

#[test]
fn an_emote_is_at_most_4_to_1_wide() {
    let l = Limits::emote();
    assert!(probe(&png(400, 100), &l).is_ok());
    assert!(probe(&png(1000, 250), &l).is_ok());
    for (w, h) in [(401, 100), (1000, 249), (5, 1)] {
        let Err(MediaError::BadShape(message)) = probe(&png(w, h), &l) else {
            panic!("{w}x{h} is refused as too wide");
        };
        assert!(message.contains("4:1"), "{message}");
    }
    // Badges and paints have their own shape rules (the API's), none here.
    assert!(probe(&png(500, 100), &Limits::badge()).is_ok());
}

#[test]
fn an_emote_is_at_most_1_to_8_tall() {
    assert_eq!(EmoteRules::MAX_TALL, 8);
    let l = Limits::emote();
    assert_eq!(l.max_tall, Some(8));
    // Exactly 1:8 passes.
    assert!(probe(&png(100, 800), &l).is_ok());
    assert!(probe(&png(125, 1000), &l).is_ok());
    for (w, h) in [(100, 801), (10, 1000), (1, 9)] {
        let Err(MediaError::BadShape(message)) = probe(&png(w, h), &l) else {
            panic!("{w}x{h} is refused as too tall");
        };
        assert!(message.contains("1:8"), "{message}");
        assert!(message.contains(&format!("{w}×{h} px")), "{message}");
    }
    // An emote stored before the rule is made again at its shape.
    let tall = png(10, 1000);
    assert!(encode::transcode(&tall, &Limits::emote()).is_err());
    let made = encode::transcode(&tall, &Limits::emote_original())
        .expect("a 1:100 original makes its files again");
    assert!(!made.webp.is_empty());
    // Badges and paints have no tall rule here.
    assert!(probe(&png(100, 500), &Limits::badge()).is_ok());
}

#[test]
fn an_emote_animation_has_at_most_1000_frames() {
    let l = Limits::emote();
    assert!(probe(&gif_with_delay(2, 2, 1000, 20), &l).is_ok());
    let Err(MediaError::TooLarge(message)) = probe(&gif_with_delay(2, 2, 1001, 20), &l) else {
        panic!("1001 frames is refused");
    };
    assert_eq!(message, "Animation exceeds the limit of 1000 frames.");
}

#[test]
fn an_emote_gif_with_0_or_10_ms_delays_is_taken_and_shown_at_100_ms() {
    // At most 50 fps: a frame is never shown for less than 20 ms. Shorter delays aren't refused;
    // browsers show them for 100 ms and so do we.
    assert_eq!(shown_ms(0), 100);
    assert_eq!(shown_ms(10), 100);
    assert_eq!(shown_ms(19), 100);
    assert_eq!(shown_ms(20), 20);
    // An APNG may ask for 18 hours a frame.
    assert_eq!(shown_ms(65_535_000), 60_000);
    let l = Limits::emote();
    for delay in [0, 10] {
        let file = gif_with_delay(8, 8, 3, delay);
        let mut shown = Vec::new();
        let (_, frames) = decode_frames(&file, &l, &mut |_, _, ms| {
            shown.push(shown_ms(ms));
            Ok(())
        })
        .unwrap();
        assert_eq!(frames, 3);
        assert_eq!(shown, vec![100, 100, 100], "delay {delay} ms");
        assert!(probe(&file, &l).is_ok());
    }
    // 20 ms (50 fps) is kept as it is.
    let mut shown = Vec::new();
    decode_frames(&gif_with_delay(8, 8, 2, 20), &l, &mut |_, _, ms| {
        shown.push(shown_ms(ms));
        Ok(())
    })
    .unwrap();
    assert_eq!(shown, vec![20, 20]);
}

fn gif_with_delay(w: u32, h: u32, frames: u32, delay_ms: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        for i in 0..frames {
            enc.encode_frame(Frame::from_parts(
                gradient(w, h, (i * 40) as u8),
                0,
                0,
                Delay::from_numer_denom_ms(delay_ms, 1),
            ))
            .unwrap();
        }
    }
    out
}

#[test]
fn badge_limits_follow_the_badge_spec() {
    let l = Limits::badge();
    assert_eq!(l.max_bytes, 24 * 1024 * 1024);
    assert_eq!(l.max_frames, 500);
    assert_eq!(l.max_duration_ms, 10_000);
    // A 512×512 animation of 500 frames is exactly the work cap (ADR 0058).
    assert_eq!(l.max_total_pixels, 512 * 512 * 500);
    // Bigger than the master is fine: it is scaled down.
    assert!(probe(&png(1024, 1024), &l).is_ok());
    assert!(matches!(
        probe(&png(2049, 2049), &l),
        Err(MediaError::TooLarge(_))
    ));

    // 500 frames of 20 ms is 10 s, the most there can be; the 501st is refused for its count.
    assert!(probe(&gif_with_delay(8, 8, 500, 20), &l).is_ok());
    let Err(MediaError::TooLarge(message)) = probe(&gif_with_delay(8, 8, 501, 20), &l) else {
        panic!("501 frames is refused");
    };
    assert_eq!(message, "Animation exceeds the limit of 500 frames.");

    // 10 seconds exactly fits; one frame more doesn't.
    assert!(probe(&gif_with_delay(8, 8, 5, 2000), &l).is_ok());
    let Err(MediaError::TooLarge(message)) = probe(&gif_with_delay(8, 8, 6, 2000), &l) else {
        panic!("12 seconds is refused");
    };
    assert_eq!(
        message,
        "Animation exceeds the maximum duration of 10 seconds."
    );
    // Frames under 20 ms show for 100 ms, so 101 of them run 10.1 s.
    assert!(matches!(
        probe(&gif_with_delay(8, 8, 101, 10), &l),
        Err(MediaError::TooLarge(_))
    ));
    // The default has no duration cap.
    assert!(probe(&gif_with_delay(8, 8, 6, 2000), &Limits::default()).is_ok());

    // Over 24 MB is refused, at most 24 MB decodes.
    assert!(probe(&padded_png(96, 96, BADGE_MAX_BYTES), &l).is_ok());
    assert!(matches!(
        probe(&padded_png(96, 96, BADGE_MAX_BYTES + 1), &l),
        Err(MediaError::TooLarge(_))
    ));
}

#[test]
fn paint_limits_follow_the_badge_animation_rules() {
    let l = Limits::paint();
    assert_eq!(l.max_bytes, 8 * 1024 * 1024);
    assert_eq!(l.max_frames, 500);
    assert_eq!(l.max_duration_ms, 10_000);
    assert_eq!(l.max_total_pixels, 512 * 512 * 500);
    // Wide pictures: 4096 px a side, so 512 tall can be 8:1.
    assert!(probe(&png(4096, 512), &l).is_ok());
    assert!(matches!(
        probe(&png(4097, 512), &l),
        Err(MediaError::TooLarge(_))
    ));
    assert!(probe(&gif_with_delay(8, 8, 500, 20), &l).is_ok());
    assert!(matches!(
        probe(&gif_with_delay(8, 8, 501, 20), &l),
        Err(MediaError::TooLarge(_))
    ));
    assert!(matches!(
        probe(&gif_with_delay(8, 8, 6, 2000), &l),
        Err(MediaError::TooLarge(_))
    ));
    assert!(probe(&padded_png(96, 96, PAINT_MAX_BYTES), &l).is_ok());
    assert!(matches!(
        probe(&padded_png(96, 96, PAINT_MAX_BYTES + 1), &l),
        Err(MediaError::TooLarge(_))
    ));
}

#[test]
fn animated_avif_keeps_to_its_work_budget_dropping_the_largest_size_first() {
    // 256×64 (4:1): 1x is 128×32, 2x to 4x stay 256×64 (never scaled up): 53,248 px of AVIF
    // work per frame. A budget one short of 10 frames' worth stops 4x at the tenth frame (its
    // WebP stands); the rest fit.
    let per_frame = 128 * 32 + 3 * 256 * 64;
    let out = crate::encode::transcode_with_avif_budget(
        &apng(256, 64, 10),
        &Limits::emote(),
        &crate::encode::Profile::EMOTE,
        per_frame * 10 - 1,
    )
    .unwrap();
    assert!(out.animated);
    let names: Vec<&str> = out.avif.iter().map(|v| v.name.as_str()).collect();
    assert!(!names.contains(&"4x.avif"), "{names:?}");
    assert!(names.contains(&"1x.avif"), "{names:?}");
    assert!(out.webp.iter().any(|v| v.name == "4x_static.webp"));
    assert!(out.webp.iter().any(|v| v.name == "4x.webp"));
    // The built-in budget: a 4:1 emote gets animated AVIF at every size up to 65 frames.
    assert_eq!(crate::encode::ANIMATED_AVIF_MAX_PIXELS / 122_880, 65);
}

#[test]
fn animated_avif_is_listed_only_when_smaller_and_as_close_to_the_source() {
    use crate::avis::Finished;
    let f = |bytes: usize, psnr: f64, webp_bytes: usize, webp_psnr: f64| Finished {
        bytes: vec![0; bytes],
        psnr,
        webp_psnr: Some(webp_psnr),
        webp_bytes: Some(webp_bytes),
    };
    assert!(f(100, 45.0, 100, 45.0).beats_webp());
    assert!(f(90, 46.0, 100, 45.0).beats_webp());
    assert!(!f(101, 46.0, 100, 45.0).beats_webp(), "larger");
    assert!(!f(50, 44.9, 100, 45.0).beats_webp(), "smaller but worse");
    let unmeasured = Finished {
        webp_psnr: None,
        ..f(50, 45.0, 100, 45.0)
    };
    assert!(
        !unmeasured.beats_webp(),
        "a WebP that didn't decode can't be compared"
    );
}

#[test]
fn a_set_cancel_flag_stops_a_transcode_at_once() {
    use std::sync::atomic::AtomicBool;
    let cancel = AtomicBool::new(true);
    let started = std::time::Instant::now();
    let result = encode::transcode_cancellable(
        &png(512, 512),
        &Limits::emote(),
        &encode::Profile::EMOTE,
        &cancel,
    );
    assert!(matches!(result, Err(MediaError::Cancelled)));
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    let cancel = AtomicBool::new(false);
    assert!(
        encode::transcode_cancellable(
            &png(64, 64),
            &Limits::emote(),
            &encode::Profile::EMOTE,
            &cancel
        )
        .is_ok()
    );
}

mod config_env {
    use crate::Limits;
    use crate::config::{Ladder, MediaConfig};
    use crate::encode::Profile;

    fn env(pairs: &'static [(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn nothing_set_is_the_built_in_numbers() {
        let c = MediaConfig::from_env(|_| None).unwrap();
        assert_eq!(c, MediaConfig::builtin());
        assert_eq!(c.badge.max_side, 2048);
        assert_eq!(c.paint.max_side, 4096);
        assert_eq!(c.ladder, Ladder::BUILTIN);
        // An empty value counts as unset.
        let blank = MediaConfig::from_env(env(&[("CYEX_TV_LIMIT_BADGE_MAX_BYTES", "  ")])).unwrap();
        assert_eq!(blank, c);
        // The compiled profiles hold the same ladder.
        let c: &'static MediaConfig = Box::leak(Box::new(c));
        assert_eq!(c.badge_profile(), Profile::BADGE);
        assert_eq!(c.paint_profile(), Profile::PAINT);
        assert_eq!(*Profile::badge(), Profile::BADGE);
        assert_eq!(*Profile::paint(), Profile::PAINT);
    }

    #[test]
    fn each_kind_reads_its_own_variables() {
        let c = MediaConfig::from_env(env(&[
            ("CYEX_TV_LIMIT_BADGE_MAX_SIDE", "4096"),
            ("CYEX_TV_LIMIT_BADGE_MAX_TOTAL_PIXELS", "128000000"),
            ("CYEX_TV_LIMIT_BADGE_MAX_DURATION_MS", "none"),
            ("CYEX_TV_LIMIT_PAINT_MAX_BYTES", " 16777216 "),
            ("CYEX_TV_LIMIT_DEFAULT_MAX_BYTES", "1048576"),
        ]))
        .unwrap();
        assert_eq!(c.badge.max_side, 4096);
        assert_eq!(c.badge.max_total_pixels, 128_000_000);
        assert_eq!(c.badge.max_duration_ms, u64::MAX);
        assert_eq!(c.badge.max_bytes, 24 * 1024 * 1024);
        assert_eq!(c.paint.max_bytes, 16 * 1024 * 1024);
        assert_eq!(c.default.max_bytes, 1024 * 1024);
        assert_eq!(c.max_upload_bytes(), 24 * 1024 * 1024);
    }

    #[test]
    fn the_ladder_reads_its_variables_and_the_profiles_follow() {
        let c = MediaConfig::from_env(env(&[
            ("CYEX_TV_LIMIT_BADGE_MASTER_PX", "1024"),
            ("CYEX_TV_LIMIT_BADGE_CHAT_ANIMATED_BYTES", "262144"),
            ("CYEX_TV_LIMIT_BADGE_256_ANIMATED_BYTES", "3145728"),
            ("CYEX_TV_LIMIT_BADGE_ORIGINAL_PX", "2048"),
            ("CYEX_TV_LIMIT_BADGE_ORIGINAL_ANIMATED_BYTES", "1048576"),
            ("CYEX_TV_LIMIT_PAINT_512_ANIMATED_BYTES", "2097152"),
        ]))
        .unwrap();
        assert_eq!(c.ladder.badge_master, 1024);
        assert_eq!(c.ladder.badge_chat_animated_bytes, 256 * 1024);
        assert_eq!(c.ladder.badge_large[0].max_animated_bytes, 1024 * 1024);
        assert_eq!(c.ladder.badge_large[1].max_animated_bytes, 3 * 1024 * 1024);
        assert_eq!(c.ladder.badge_original.px, 2048);
        assert_eq!(c.ladder.paint_large[0].max_animated_bytes, 2 * 1024 * 1024);
        // A profile built from it: a 2000 px badge is mastered at 1024 and its original is 2000.
        let c: &'static MediaConfig = Box::leak(Box::new(c));
        let badge = c.badge_profile();
        assert_eq!(badge.master_size(2000, 2000), Some((1024, 1024)));
        let steps = badge.steps(2000, 2000);
        let original = steps.iter().find(|s| s.stem == "original").unwrap();
        assert_eq!(original.size, (2000, 2000));
        assert_eq!(original.max_animated_bytes, Some(1024 * 1024));
        let large = steps.iter().find(|s| s.stem == "256").unwrap();
        assert_eq!(large.max_animated_bytes, Some(3 * 1024 * 1024));
        assert_eq!(
            steps
                .iter()
                .find(|s| s.stem == "1x")
                .unwrap()
                .max_animated_bytes,
            Some(256 * 1024)
        );
    }

    #[test]
    fn a_value_that_does_not_read_is_an_error_naming_the_variable() {
        for (name, value) in [
            ("CYEX_TV_LIMIT_BADGE_MAX_BYTES", "eight"),
            ("CYEX_TV_LIMIT_BADGE_MAX_BYTES", "0"),
            ("CYEX_TV_LIMIT_BADGE_MAX_BYTES", "-5"),
            ("CYEX_TV_LIMIT_BADGE_MAX_FRAMES", "1.5"),
            ("CYEX_TV_LIMIT_BADGE_MAX_DURATION_MS", "soon"),
            ("CYEX_TV_LIMIT_BADGE_MAX_DURATION_MS", "0"),
            ("CYEX_TV_LIMIT_BADGE_MASTER_PX", "8"),
            ("CYEX_TV_LIMIT_BADGE_512_ANIMATED_BYTES", "lots"),
            ("CYEX_TV_LIMIT_PAINT_MAX_SIDE", "99999999"),
        ] {
            let err = MediaConfig::from_env(|n| (n == name).then(|| value.to_owned())).unwrap_err();
            assert!(err.starts_with(name), "{err}");
        }
    }

    #[test]
    fn emote_variables_are_not_read_any_more() {
        // Emote rules are fixed (ADR 0031): these change nothing, and don't fail either.
        let c = MediaConfig::from_env(env(&[
            ("CYEX_TV_LIMIT_EMOTE_MAX_SIDE", "16"),
            ("CYEX_TV_LIMIT_EMOTE_MAX_BYTES", "1"),
            ("CYEX_TV_LIMIT_ROLE_EMOTE_MAX_FRAMES", "3"),
        ]))
        .unwrap();
        assert_eq!(c, MediaConfig::builtin());
        assert_eq!(Limits::emote().max_side, 1000);
    }

    #[test]
    fn the_process_wide_config_is_the_built_in_numbers_without_variables() {
        // The test environment sets none of the variables.
        assert_eq!(*MediaConfig::current(), MediaConfig::builtin());
        assert_eq!(Limits::emote(), crate::EmoteRules::limits());
        assert_eq!(Limits::badge(), Limits::builtin_badge());
        assert_eq!(Limits::paint(), Limits::builtin_paint());
        assert_eq!(Limits::default(), Limits::builtin_default());
    }
}

mod role_overrides {
    use super::{gif, png};
    use crate::config::{MediaConfig, MediaKind, Overrides};
    use crate::{Limits, MediaError, decoder_limits, probe};

    #[test]
    fn no_override_is_the_configured_limits() {
        let c = MediaConfig::builtin();
        for (kind, l) in [(MediaKind::Badge, c.badge), (MediaKind::Paint, c.paint)] {
            assert_eq!(c.effective(kind, Overrides::default()), l);
        }
    }

    #[test]
    fn a_badge_or_paint_may_go_above_the_configured_numbers_up_to_the_ceiling() {
        let c = MediaConfig::builtin();
        let big = c.effective(
            MediaKind::Badge,
            Overrides {
                max_bytes: Some(12 * 1024 * 1024),
                max_side: Some(4096),
                max_frames: Some(200),
            },
        );
        assert_eq!(big.max_bytes, 12 * 1024 * 1024);
        assert_eq!((big.max_side, big.max_frames), (4096, 200));
        // The rest stays as configured.
        assert_eq!(big.max_total_pixels, c.badge.max_total_pixels);
        assert_eq!(big.max_duration_ms, c.badge.max_duration_ms);
        // Past the ceiling is cut to it.
        let cut = c.effective(
            MediaKind::Badge,
            Overrides {
                max_bytes: Some(usize::MAX),
                max_side: Some(u32::MAX),
                max_frames: Some(u32::MAX),
            },
        );
        let ceiling = c.ceiling(MediaKind::Badge);
        assert_eq!(
            (cut.max_bytes, cut.max_side, cut.max_frames),
            (ceiling.max_bytes, ceiling.max_side, ceiling.max_frames)
        );
        assert_eq!(ceiling.max_bytes, 24 * 1024 * 1024);
        assert_eq!(c.ceiling(MediaKind::Paint).max_side, 6144);
        // Lowering works too, and never to nothing.
        let low = c.effective(
            MediaKind::Paint,
            Overrides {
                max_bytes: Some(0),
                max_side: Some(256),
                ..Overrides::default()
            },
        );
        assert_eq!((low.max_bytes, low.max_side), (1, 256));
    }

    #[test]
    fn the_ceilings_read_their_variables_and_never_sit_below_the_configured_numbers() {
        let c = MediaConfig::from_env(|n| {
            match n {
                "CYEX_TV_LIMIT_ROLE_BADGE_MAX_SIDE" => Some("3000"),
                "CYEX_TV_LIMIT_ROLE_BADGE_MAX_BYTES" => Some("4194304"),
                "CYEX_TV_LIMIT_BADGE_MAX_BYTES" => Some("6291456"),
                "CYEX_TV_LIMIT_ROLE_PAINT_MAX_BYTES" => Some("4194304"),
                "CYEX_TV_LIMIT_PAINT_MAX_BYTES" => Some("20971520"),
                "CYEX_TV_LIMIT_ROLE_PAINT_MAX_FRAMES" => Some("700"),
                _ => None,
            }
            .map(str::to_owned)
        })
        .unwrap();
        let b = c.ceiling(MediaKind::Badge);
        assert_eq!(b.max_side, 3000);
        // A badge's bytes have no role ceiling to set (ADR 0115): its variable changes nothing, and
        // a job from before the configured number was lowered still decodes.
        assert_eq!(b.max_bytes, crate::BADGE_MAX_BYTES);
        // A paint's configured 20 MB is above the 4 MB ceiling asked for: the ceiling follows it.
        assert_eq!(c.ceiling(MediaKind::Paint).max_bytes, 20 * 1024 * 1024);
        assert_eq!(c.ceiling(MediaKind::Paint).max_frames, 700);
        assert!(
            MediaConfig::from_env(
                |n| (n == "CYEX_TV_LIMIT_ROLE_BADGE_MAX_SIDE").then(|| "0".into())
            )
            .is_err()
        );
        // The upload body is cut at the biggest ceiling.
        assert_eq!(MediaConfig::builtin().max_upload_bytes(), 24 * 1024 * 1024);
    }

    #[test]
    fn the_decoder_allocation_grows_with_the_side_and_stays_bounded() {
        let c = MediaConfig::builtin();
        let alloc = |l: &Limits| decoder_limits(l).max_alloc.unwrap();
        // What it was for every kind: 64 MB.
        assert_eq!(alloc(&Limits::emote()), 64 * 1024 * 1024);
        assert_eq!(alloc(&c.badge), 64 * 1024 * 1024);
        let badge = c.effective(
            MediaKind::Badge,
            Overrides {
                max_side: Some(4096),
                ..Overrides::default()
            },
        );
        assert_eq!(alloc(&badge), 4096 * 4096 * 8);
        // The biggest anything can be: bounded by the ceilings and the pixel cap.
        let biggest = [MediaKind::Badge, MediaKind::Paint]
            .into_iter()
            .map(|k| {
                let l = c.effective(
                    k,
                    Overrides {
                        max_side: Some(u32::MAX),
                        ..Overrides::default()
                    },
                );
                alloc(&l)
            })
            .max()
            .unwrap();
        assert!(biggest <= 6144 * 6144 * 8, "{biggest}");
    }

    #[test]
    fn a_raised_side_lets_a_bigger_picture_through_and_the_default_still_refuses_it() {
        let c = MediaConfig::builtin();
        let file = png(2100, 2100);
        assert!(matches!(
            probe(&file, &c.badge),
            Err(MediaError::TooLarge(_))
        ));
        let raised = c.effective(
            MediaKind::Badge,
            Overrides {
                max_side: Some(3000),
                ..Overrides::default()
            },
        );
        assert_eq!(probe(&file, &raised).unwrap().width, 2100);
        // And lowered: a small picture is refused where the default takes it.
        let small = c.effective(
            MediaKind::Badge,
            Overrides {
                max_side: Some(64),
                ..Overrides::default()
            },
        );
        assert!(probe(&png(96, 96), &c.badge).is_ok());
        assert!(matches!(
            probe(&png(96, 96), &small),
            Err(MediaError::TooLarge(_))
        ));
        let few = c.effective(
            MediaKind::Badge,
            Overrides {
                max_frames: Some(2),
                ..Overrides::default()
            },
        );
        assert!(matches!(
            probe(&gif(8, 8, 3), &few),
            Err(MediaError::TooLarge(_))
        ));
    }
}

/// A red disc with a soft (partly transparent) rim on a fully transparent black ground: the
/// shape that showed dark, ragged outlines once resized as straight RGBA (2026/11/30).
fn soft_disc(side: u32) -> RgbaImage {
    let c = side as f32 / 2.0;
    let r = side as f32 * 0.4;
    let rim = side as f32 * 0.06;
    RgbaImage::from_fn(side, side, |x, y| {
        let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
        let a = ((r - d) / rim + 0.5).clamp(0.0, 1.0);
        if a == 0.0 {
            Rgba([0, 0, 0, 0])
        } else {
            Rgba([255, 0, 0, (a * 255.0).round() as u8])
        }
    })
}

fn png_of(img: &RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn resizing_keeps_soft_edges_clean() {
    let src = soft_disc(128);
    let small = encode::Source::new(&src).resize((32, 32));
    let mut rim = 0;
    for p in small.pixels() {
        if p[3] == 0 {
            continue;
        }
        if p[3] < 250 {
            rim += 1;
        }
        // No black mixed into the rim: every visible pixel is still red.
        assert!(
            p[0] >= 250 && p[1] <= 4 && p[2] <= 4,
            "edge pixel darkened: {p:?}"
        );
    }
    assert!(rim > 8, "the rim keeps its partial alpha ({rim} pixels)");
    // The coverage (total alpha) survives within 2%.
    let cover =
        |i: &RgbaImage, scale: f32| i.pixels().map(|p| f32::from(p[3])).sum::<f32>() * scale;
    let (a, b) = (cover(&src, 1.0 / 16.0), cover(&small, 1.0));
    assert!((a - b).abs() / a < 0.02, "{a} vs {b}");
}

#[test]
fn emote_files_keep_soft_alpha_edges() {
    let src = soft_disc(128);
    let out = encode::transcode(&png_of(&src), &Limits::default()).unwrap();
    let file = |name: &str| {
        let v = out
            .webp
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        image::load_from_memory_with_format(&v.bytes, ImageFormat::WebP)
            .unwrap()
            .to_rgba8()
    };
    // 4x is the picture's own size: the alpha plane is lossless, so every edge level survives.
    let big = file("4x.webp");
    for (s, o) in src.pixels().zip(big.pixels()) {
        assert!(s[3].abs_diff(o[3]) <= 2, "alpha {} became {}", s[3], o[3]);
    }
    // 1x is resized: the rim stays red (lossy colour allows a little), never dark.
    let small = file("1x.webp");
    for p in small.pixels().filter(|p| p[3] >= 48) {
        assert!(
            p[0] >= 200 && p[1] <= 50 && p[2] <= 50,
            "1x edge pixel darkened: {p:?}"
        );
    }
}

/// The resize as it was before frames were premultiplied once: kept here to prove the shared
/// premultiply gives the same pixels.
fn resized_each_time(frame: &RgbaImage, (w, h): (u32, u32)) -> RgbaImage {
    if frame.dimensions() == (w, h) {
        return frame.clone();
    }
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
    let small = image::imageops::resize(&pre, w, h, image::imageops::FilterType::Lanczos3);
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

#[test]
fn shared_premultiply_gives_identical_pixels() {
    let frames = [
        soft_disc(128),
        gradient(96, 64, 0),
        gradient(96, 64, 120),
        RgbaImage::from_fn(80, 80, |x, y| {
            Rgba([
                (x * 3) as u8,
                (y * 3) as u8,
                90,
                ((x + y) * 255 / 158) as u8,
            ])
        }),
    ];
    for frame in &frames {
        let src = encode::Source::new(frame);
        // Several sizes from one source, as one frame is for every scale; a same-size pass too.
        let (w, h) = frame.dimensions();
        for size in [(32, 32), (48, 32), (w / 2, h / 2), (w, h), (20, 20)] {
            assert_eq!(
                src.resize(size).as_raw(),
                resized_each_time(frame, size).as_raw(),
                "size {size:?}"
            );
        }
    }
}

#[test]
fn a_released_source_drops_its_float_copy_and_still_resizes() {
    let frame = gradient(64, 64, 0);
    let mut src = encode::Source::new(&frame);
    assert!(!src.holds_copy());
    let small = src.resize((16, 16));
    assert!(src.holds_copy());
    src.release();
    assert!(!src.holds_copy());
    // The same size copies the frame and needs no float copy; a smaller one makes it again.
    assert_eq!(src.resize((64, 64)), frame);
    assert!(!src.holds_copy());
    assert_eq!(src.resize((16, 16)), small);
}

// Animations made of sub-rectangles, with every dispose and blend mode: each decoded frame must be
// the composite the format's spec gives, and the transcoded files must keep it (no ghost trails).

mod compositing {
    use super::*;
    use crate::encode::transcode;

    const W: u32 = 48;
    const H: u32 = 32;
    const SIDE: u32 = 12;
    const FRAMES: u32 = 5;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Dispose {
        None,
        Background,
        Previous,
    }

    /// One frame: its rectangle's pixels, where it goes, and how it is drawn and cleared.
    #[derive(Clone, Debug)]
    struct Sub {
        x: u32,
        y: u32,
        img: RgbaImage,
        dispose: Dispose,
        blend: bool,
    }

    /// The moving content of frame `i`: an opaque square in a transparent border, and (with
    /// `soft`) a half-transparent top row, so blending shows.
    fn sprite(i: u32, soft: bool) -> RgbaImage {
        let colour = [
            [220, 40, 40],
            [40, 200, 40],
            [40, 40, 220],
            [230, 200, 30],
            [200, 40, 200],
        ];
        let [r, g, b] = colour[(i % 5) as usize];
        RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            if (2..SIDE - 2).contains(&x) && (2..SIDE - 2).contains(&y) {
                Rgba([r, g, b, 255])
            } else if soft && y == 0 {
                Rgba([0, 0, 255, 128])
            } else {
                Rgba([0, 0, 0, 0])
            }
        })
    }

    /// Frames that move right and down, one mode for all; `full_first`: frame 0 covers the
    /// canvas (APNG's default image must). `opaque`: solid squares with no transparent pixels.
    fn frames(
        dispose: Dispose,
        blend: bool,
        soft: bool,
        full_first: bool,
        opaque: bool,
    ) -> Vec<Sub> {
        (0..FRAMES)
            .map(|i| {
                let img = if opaque {
                    let [r, g, b, _] = sprite(i, false).get_pixel(SIDE / 2, SIDE / 2).0;
                    RgbaImage::from_pixel(SIDE, SIDE, Rgba([r, g, b, 255]))
                } else {
                    sprite(i, soft)
                };
                let (x, y) = (8 * i, 4 * i);
                if i == 0 && full_first {
                    let mut full = RgbaImage::new(W, H);
                    image::imageops::replace(&mut full, &img, 0, 0);
                    Sub {
                        x: 0,
                        y: 0,
                        img: full,
                        dispose,
                        blend,
                    }
                } else {
                    Sub {
                        x,
                        y,
                        img,
                        dispose,
                        blend,
                    }
                }
            })
            .collect()
    }

    /// Non-premultiplied alpha-over, as the WebP and APNG specs give it.
    fn over(src: Rgba<u8>, dst: Rgba<u8>) -> Rgba<u8> {
        let sa = f32::from(src[3]) / 255.0;
        let da = f32::from(dst[3]) / 255.0;
        let a = sa + da * (1.0 - sa);
        if a <= 0.0 {
            return Rgba([0, 0, 0, 0]);
        }
        let c = |i: usize| {
            ((f32::from(src[i]) * sa + f32::from(dst[i]) * da * (1.0 - sa)) / a).round() as u8
        };
        Rgba([c(0), c(1), c(2), (a * 255.0).round() as u8])
    }

    /// The frames as the spec composites them over a transparent canvas ("dispose to
    /// background" clears to transparent, whatever background colour the file names).
    fn reference(frames: &[Sub], apng: bool) -> Vec<RgbaImage> {
        let mut canvas = RgbaImage::new(W, H);
        let mut out = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            let before = canvas.clone();
            for (dx, dy, p) in f.img.enumerate_pixels() {
                let c = canvas.get_pixel_mut(f.x + dx, f.y + dy);
                *c = if f.blend { over(*p, *c) } else { *p };
            }
            out.push(canvas.clone());
            // APNG: "previous" on the first frame is "background".
            let dispose = if apng && i == 0 && f.dispose == Dispose::Previous {
                Dispose::Background
            } else {
                f.dispose
            };
            match dispose {
                Dispose::None => {}
                Dispose::Background => {
                    for dy in 0..f.img.height() {
                        for dx in 0..f.img.width() {
                            canvas.put_pixel(f.x + dx, f.y + dy, Rgba([0, 0, 0, 0]));
                        }
                    }
                }
                Dispose::Previous => canvas = before,
            }
        }
        out
    }

    /// The first pixel where `got` is off `want` by more than `tol` (colour compared only where
    /// both are visible), or `None`.
    fn mismatch(got: &RgbaImage, want: &RgbaImage, tol: u8) -> Option<String> {
        assert_eq!(got.dimensions(), want.dimensions());
        for (x, y, w) in want.enumerate_pixels() {
            let g = got.get_pixel(x, y);
            let alpha_off = g[3].abs_diff(w[3]) > tol;
            let colour_off = g[3] > 32 && w[3] > 32 && (0..3).any(|i| g[i].abs_diff(w[i]) > tol);
            if alpha_off || colour_off {
                return Some(format!("({x},{y}) is {:?}, should be {:?}", g.0, w.0));
            }
        }
        None
    }

    /// Every frame, and every delay, of a decoded file.
    fn decoded(bytes: &[u8]) -> (Vec<RgbaImage>, Vec<u32>) {
        let (mut out, mut delays) = (Vec::new(), Vec::new());
        decode_frames(bytes, &Limits::emote_original(), &mut |_, frame, delay| {
            delays.push(delay);
            out.push(frame);
            Ok(())
        })
        .unwrap();
        (out, delays)
    }

    fn check_decode(label: &str, bytes: &[u8], want: &[RgbaImage], tol: u8) {
        let (got, delays) = decoded(bytes);
        assert_eq!(got.len(), want.len(), "{label}");
        assert!(delays.iter().all(|&d| d == 100), "{label}: {delays:?}");
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            if let Some(m) = mismatch(g, w, tol) {
                panic!("{label}: frame {i}: {m}");
            }
        }
    }

    /// The transcoded 4x file (the canvas's own size here) decodes to the same frames: nothing
    /// that should be transparent shows, nothing that should show is gone.
    fn check_transcode(label: &str, bytes: &[u8], want: &[RgbaImage]) {
        let out = transcode(bytes, &Limits::default()).unwrap();
        let file = out.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        assert_eq!((file.width, file.height), (W, H), "{label}");
        let (got, delays) = decoded(&file.bytes);
        assert_eq!(got.len(), want.len(), "{label}");
        assert!(delays.iter().all(|&d| d == 100), "{label}: {delays:?}");
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            for (x, y, wp) in w.enumerate_pixels() {
                let a = g.get_pixel(x, y)[3];
                assert!(
                    !(wp[3] == 0 && a > 16) && !(wp[3] == 255 && a < 230),
                    "{label}: transcoded frame {i} ({x},{y}) has alpha {a}, should be {}",
                    wp[3]
                );
            }
        }
    }

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn le24(v: u32) -> [u8; 3] {
        let b = v.to_le_bytes();
        [b[0], b[1], b[2]]
    }

    /// The image chunks (`ALPH`, `VP8 `, `VP8L`) of a still WebP.
    fn image_chunks(webp: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut pos = 12;
        while pos + 8 <= webp.len() {
            let size = u32::from_le_bytes(webp[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let end = pos + 8 + size + (size & 1);
            if matches!(&webp[pos..pos + 4], b"ALPH" | b"VP8 " | b"VP8L") {
                out.extend_from_slice(&webp[pos..end.min(webp.len())]);
            }
            pos = end;
        }
        assert!(!out.is_empty());
        out
    }

    /// A frame's pixels as a still WebP's chunks: lossless (`image`'s encoder) or lossy
    /// (libwebp; an opaque frame comes out as a bare `VP8 ` chunk, without `ALPH`).
    fn frame_chunks(img: &RgbaImage, lossy: bool) -> Vec<u8> {
        if lossy {
            use webp_animation::{
                EncoderOptions, EncodingConfig, EncodingType, LossyEncodingConfig,
            };
            let mut enc = webp_animation::Encoder::new_with_options(
                img.dimensions(),
                EncoderOptions {
                    encoding_config: Some(EncodingConfig {
                        quality: 95.0,
                        method: 4,
                        encoding_type: EncodingType::Lossy(LossyEncodingConfig::default()),
                    }),
                    ..EncoderOptions::default()
                },
            )
            .unwrap();
            enc.add_frame(img.as_raw(), 0).unwrap();
            image_chunks(&enc.finalize(1).unwrap())
        } else {
            let mut out = Cursor::new(Vec::new());
            img.write_to(&mut out, ImageFormat::WebP).unwrap();
            image_chunks(&out.into_inner())
        }
    }

    /// An animated WebP assembled by hand (RIFF, VP8X, ANIM, one ANMF per frame), so each frame
    /// carries its own rectangle and flags. The ANIM background is opaque white, which readers
    /// ignore (browsers clear to transparent).
    fn anim_webp(frames: &[Sub], lossy: bool) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        let mut vp8x = vec![0x12, 0, 0, 0]; // alpha, animation
        vp8x.extend_from_slice(&le24(W - 1));
        vp8x.extend_from_slice(&le24(H - 1));
        body.extend(chunk(b"VP8X", &vp8x));
        body.extend(chunk(b"ANIM", &[255, 255, 255, 255, 0, 0]));
        for f in frames {
            assert!(f.x % 2 == 0 && f.y % 2 == 0);
            let mut anmf = Vec::new();
            anmf.extend_from_slice(&le24(f.x / 2));
            anmf.extend_from_slice(&le24(f.y / 2));
            anmf.extend_from_slice(&le24(f.img.width() - 1));
            anmf.extend_from_slice(&le24(f.img.height() - 1));
            anmf.extend_from_slice(&le24(100));
            let no_blend = if f.blend { 0 } else { 2 };
            let dispose = u8::from(f.dispose == Dispose::Background);
            anmf.push(no_blend | dispose);
            anmf.extend(frame_chunks(&f.img, lossy));
            body.extend(chunk(b"ANMF", &anmf));
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn animated_webp_sub_rectangles_composite_per_the_spec() {
        for dispose in [Dispose::None, Dispose::Background] {
            for blend in [true, false] {
                // Lossless frames with transparency and a half-transparent row.
                let subs = frames(dispose, blend, true, false, false);
                let want = reference(&subs, false);
                let label = format!("lossless {dispose:?} blend={blend}");
                let bytes = anim_webp(&subs, false);
                check_decode(&label, &bytes, &want, 2);
                check_transcode(&label, &bytes, &want);
                // Opaque lossy frames: a bare VP8 chunk, no ALPH.
                let subs = frames(dispose, blend, false, false, true);
                let want = reference(&subs, false);
                let label = format!("lossy opaque {dispose:?} blend={blend}");
                let bytes = anim_webp(&subs, true);
                check_decode(&label, &bytes, &want, 12);
                check_transcode(&label, &bytes, &want);
            }
        }
        // The shape other emote sites write: dispose to background on every frame, no blend on
        // the first, blend on the rest.
        let mut subs = frames(Dispose::Background, true, true, false, false);
        subs[0].blend = false;
        let want = reference(&subs, false);
        let bytes = anim_webp(&subs, false);
        check_decode("emote-site shape", &bytes, &want, 2);
        check_transcode("emote-site shape", &bytes, &want);
    }

    #[test]
    fn a_webp_frame_that_does_not_decode_is_an_error_not_a_shorter_animation() {
        let subs = frames(Dispose::Background, true, true, false, false);
        let mut bytes = anim_webp(&subs, false);
        // Break the last frame's bitstream; the chunk structure stays whole.
        let last = bytes.len() - 20;
        for b in &mut bytes[last..] {
            *b = 0xff;
        }
        let result = decode_frames(&bytes, &Limits::default(), &mut |_, _, _| Ok(()));
        assert!(matches!(result, Err(MediaError::Invalid(_))), "{result:?}");
    }

    #[test]
    fn a_lossy_webp_picture_that_is_not_the_size_the_file_says_is_refused() {
        let big = RgbaImage::from_pixel(W * 4, H * 4, Rgba([200, 30, 30, 255]));
        // A still on a canvas smaller than its picture.
        let canvas = [&[0; 4][..], &le24(W - 1), &le24(H - 1)].concat();
        let body = [
            b"WEBP".to_vec(),
            chunk(b"VP8X", &canvas),
            frame_chunks(&big, true),
        ]
        .concat();
        let still = [b"RIFF", &(body.len() as u32).to_le_bytes()[..], &body].concat();
        // An animation whose frame is smaller than the picture in it.
        let mut frame = frames(Dispose::None, true, false, false, true).remove(0);
        frame.img = big;
        let mut animation = anim_webp(&[frame], true);
        let at = animation.windows(4).position(|w| w == b"ANMF").unwrap();
        animation[at + 14..at + 17].copy_from_slice(&le24(W - 1));
        animation[at + 17..at + 20].copy_from_slice(&le24(H - 1));
        for bytes in [still, animation] {
            assert!(!webp_sizes_agree(&bytes, (W, H)));
            let result = decode_frames(&bytes, &Limits::default(), &mut |_, _, _| Ok(()));
            assert!(matches!(result, Err(MediaError::Invalid(_))), "{result:?}");
        }
        let fine = anim_webp(&frames(Dispose::None, true, false, false, true), true);
        assert!(webp_sizes_agree(&fine, (W, H)));
    }

    #[test]
    fn too_many_webp_frames_stop_before_any_frame_is_decoded() {
        let bytes = anim_webp(&frames(Dispose::None, true, true, false, false), false);
        let limits = Limits {
            max_frames: FRAMES - 1,
            ..Limits::default()
        };
        let mut calls = 0;
        let result = decode_frames(&bytes, &limits, &mut |_, _, _| {
            calls += 1;
            Ok(())
        });
        assert!(matches!(result, Err(MediaError::TooLarge(_))), "{result:?}");
        assert_eq!(calls, 0);
    }

    /// An animated GIF written frame by frame with the `gif` crate: exact palette colours,
    /// index 0 transparent.
    fn anim_gif(frames: &[Sub]) -> Vec<u8> {
        let mut palette: Vec<[u8; 3]> = vec![[0, 0, 0]];
        for f in frames {
            for p in f.img.pixels() {
                let rgb = [p[0], p[1], p[2]];
                if p[3] == 255 && !palette.contains(&rgb) {
                    palette.push(rgb);
                }
            }
        }
        let flat: Vec<u8> = palette.iter().flatten().copied().collect();
        let mut out = Vec::new();
        {
            let mut enc = gif::Encoder::new(&mut out, W as u16, H as u16, &flat).unwrap();
            enc.set_repeat(gif::Repeat::Infinite).unwrap();
            for f in frames {
                let indices: Vec<u8> = f
                    .img
                    .pixels()
                    .map(|p| {
                        if p[3] == 0 {
                            0
                        } else {
                            palette
                                .iter()
                                .position(|c| *c == [p[0], p[1], p[2]])
                                .unwrap() as u8
                        }
                    })
                    .collect();
                let mut frame = gif::Frame {
                    left: f.x as u16,
                    top: f.y as u16,
                    width: f.img.width() as u16,
                    height: f.img.height() as u16,
                    transparent: Some(0),
                    delay: 10,
                    dispose: match f.dispose {
                        Dispose::None => gif::DisposalMethod::Keep,
                        Dispose::Background => gif::DisposalMethod::Background,
                        Dispose::Previous => gif::DisposalMethod::Previous,
                    },
                    ..gif::Frame::default()
                };
                frame.buffer = std::borrow::Cow::Owned(indices);
                enc.write_frame(&frame).unwrap();
            }
        }
        out
    }

    #[test]
    fn animated_gif_disposal_composites_per_the_spec() {
        for dispose in [Dispose::None, Dispose::Background, Dispose::Previous] {
            // GIF has no partial alpha, and transparent pixels never draw (always "blend").
            let subs = frames(dispose, true, false, false, false);
            let want = reference(&subs, false);
            let label = format!("gif {dispose:?}");
            let bytes = anim_gif(&subs);
            check_decode(&label, &bytes, &want, 0);
            check_transcode(&label, &bytes, &want);
        }
    }

    fn anim_png(frames: &[Sub]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, W, H);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_animated(frames.len() as u32, 0).unwrap();
            let mut writer = enc.write_header().unwrap();
            for (i, f) in frames.iter().enumerate() {
                if i > 0 {
                    writer.set_frame_position(0, 0).unwrap();
                    writer
                        .set_frame_dimension(f.img.width(), f.img.height())
                        .unwrap();
                    writer.set_frame_position(f.x, f.y).unwrap();
                }
                writer.set_frame_delay(1, 10).unwrap();
                writer
                    .set_dispose_op(match f.dispose {
                        Dispose::None => png::DisposeOp::None,
                        Dispose::Background => png::DisposeOp::Background,
                        Dispose::Previous => png::DisposeOp::Previous,
                    })
                    .unwrap();
                writer
                    .set_blend_op(if f.blend {
                        png::BlendOp::Over
                    } else {
                        png::BlendOp::Source
                    })
                    .unwrap();
                writer.write_image_data(f.img.as_raw()).unwrap();
            }
            writer.finish().unwrap();
        }
        out
    }

    #[test]
    fn apng_dispose_and_blend_composite_per_the_spec() {
        for dispose in [Dispose::None, Dispose::Background, Dispose::Previous] {
            for blend in [true, false] {
                let subs = frames(dispose, blend, true, true, false);
                let want = reference(&subs, true);
                let label = format!("apng {dispose:?} blend={blend}");
                let bytes = anim_png(&subs);
                check_decode(&label, &bytes, &want, 1);
                check_transcode(&label, &bytes, &want);
            }
        }
    }

    /// The owner's real file, when `CYEX_TV_GHOST_SAMPLE` names it (never in the repo): writes a
    /// contact sheet of the decoded source and of the transcoded 4x file next to it. Skipped when
    /// unset.
    #[test]
    fn ghost_sample_contact_sheet() {
        let Some(path) = std::env::var_os("CYEX_TV_GHOST_SAMPLE") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        let bytes = std::fs::read(&path).unwrap();
        let out = transcode(&bytes, &Limits::emote_original()).unwrap();
        let file = out.webp.iter().find(|v| v.name == "4x.webp").unwrap();
        let (source, source_delays) = decoded(&bytes);
        let (made, made_delays) = decoded(&file.bytes);
        assert_eq!(made.len(), source.len());
        let shown: Vec<u32> = source_delays.iter().map(|&d| shown_ms(d)).collect();
        assert_eq!(made_delays, shown, "source delays {source_delays:?}");
        for (name, frames) in [("sheet-source.png", source), ("sheet-4x.png", made)] {
            let (w, h) = frames[0].dimensions();
            let cols = 6u32;
            let rows = (frames.len() as u32).div_ceil(cols);
            let mut sheet = RgbaImage::from_pixel(w * cols, h * rows, Rgba([128, 128, 128, 255]));
            for (i, f) in frames.iter().enumerate() {
                let i = i as u32;
                let mut tile = RgbaImage::from_pixel(w, h, Rgba([128, 128, 128, 255]));
                image::imageops::overlay(&mut tile, f, 0, 0);
                image::imageops::replace(
                    &mut sheet,
                    &tile,
                    i64::from(i % cols * w),
                    i64::from(i / cols * h),
                );
            }
            sheet.save(path.with_file_name(name)).unwrap();
        }
    }
}

#[test]
fn an_avatar_is_cut_to_its_centred_square_at_four_sizes() {
    // 300×100: the middle 100×100 (x 100..200) is kept, scaled up to the 256 px master.
    let mut img = RgbaImage::from_pixel(300, 100, Rgba([255, 0, 0, 255]));
    for y in 0..100 {
        for x in 100..200 {
            img.put_pixel(x, y, Rgba([0, 0, 255, 255]));
        }
    }
    let encoded = encode::transcode_with(
        &png_of(&img),
        &AvatarRules::limits(),
        &encode::Profile::AVATAR,
    )
    .unwrap();
    let sizes: Vec<_> = encoded
        .webp
        .iter()
        .map(|v| (v.name.as_str(), v.width, v.height))
        .collect();
    assert_eq!(
        sizes,
        [
            ("1x.webp", 32, 32),
            ("2x.webp", 64, 64),
            ("4x.webp", 128, 128),
            ("8x.webp", 256, 256)
        ]
    );
    // Only the blue middle is left: no red at the edges.
    let still = image::load_from_memory(&encoded.webp[3].bytes)
        .unwrap()
        .to_rgba8();
    for p in [still.get_pixel(2, 128), still.get_pixel(253, 128)] {
        assert!(p[2] > 200 && p[0] < 60, "{p:?}");
    }
}

#[test]
fn an_animated_avatar_animates_at_every_size_with_still_frames() {
    let encoded = encode::transcode_with(
        &gif(120, 80, 3),
        &AvatarRules::limits(),
        &encode::Profile::AVATAR,
    )
    .unwrap();
    assert!(encoded.animated);
    let names: Vec<&str> = encoded.webp.iter().map(|v| v.name.as_str()).collect();
    for stem in ["1x", "2x", "4x", "8x"] {
        assert!(names.contains(&format!("{stem}.webp").as_str()), "{stem}");
        assert!(
            names.contains(&format!("{stem}_static.webp").as_str()),
            "{stem}"
        );
    }
    assert!(encoded.webp.iter().all(|v| v.width == v.height));
}

#[test]
fn avatar_rules_are_fixed() {
    let l = AvatarRules::limits();
    assert_eq!(l.max_bytes, 8 * 1024 * 1024);
    assert_eq!((l.max_side, l.max_frames), (2048, 250));
    assert_eq!(l.max_duration_ms, 15_000);
    assert_eq!((l.max_aspect, l.max_tall), (None, None));
    const { assert!(!encode::Profile::EMOTE.crop_square && encode::Profile::AVATAR.crop_square) };
}

#[test]
fn pixel_hash_is_the_same_for_the_same_picture() {
    let a = probe(&png(8, 8), &Limits::default()).unwrap();
    let b = probe(&png(8, 8), &Limits::default()).unwrap();
    let c = probe(&png(9, 8), &Limits::default()).unwrap();
    assert_eq!(a.pixel_hash, b.pixel_hash);
    assert_ne!(a.pixel_hash, c.pixel_hash);
    assert_eq!(a.pixel_hash, pixel_hash(&a.first_frame));
}

#[test]
fn pixel_hash_in_pieces_is_the_hash_of_the_whole_frame() {
    use sha2::{Digest, Sha256};
    // Several pieces and an uneven rest, with see-through pixels at each piece's ends.
    let image = RgbaImage::from_fn(257, 200, |x, y| {
        let at = y * 257 + x;
        let alpha = if at % 16_384 < 2 || at % 16_384 > 16_381 {
            0
        } else {
            255
        };
        Rgba([x as u8, y as u8, (x ^ y) as u8, alpha])
    });
    let mut whole = image.clone();
    for px in whole.pixels_mut().filter(|px| px[3] == 0) {
        *px = Rgba([0; 4]);
    }
    let mut expected = Sha256::new();
    expected.update(257u32.to_le_bytes());
    expected.update(200u32.to_le_bytes());
    expected.update(whole.as_raw());
    assert_eq!(pixel_hash(&image), <[u8; 32]>::from(expected.finalize()));
}

#[test]
fn pixel_hash_ignores_colour_under_transparent_pixels() {
    let mut a = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));
    a.put_pixel(1, 1, Rgba([255, 0, 0, 0]));
    let mut b = a.clone();
    b.put_pixel(1, 1, Rgba([0, 255, 0, 0]));
    assert_eq!(pixel_hash(&a), pixel_hash(&b));
    b.put_pixel(2, 2, Rgba([0, 255, 0, 255]));
    assert_ne!(pixel_hash(&a), pixel_hash(&b));
}
