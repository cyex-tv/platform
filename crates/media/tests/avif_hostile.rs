//! AVIF files made to break the reader (ADR 0095): cut short, damaged, or with sizes and counts
//! that lie. Each must come back as an error or a correct picture, without a panic or a hang.
//!
//! Every check runs on a thread with the 2 MB stack a blocking task gets in the API and worker.
//! The damage is seeded, so a failure repeats; its message names the case.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use cyex_tv_media::avis::AvisEncoder;
use cyex_tv_media::{Limits, MediaError, decode_frames, probe};
use image::{Rgba, RgbaImage};
use zenavif_parse::AvifParser;

/// Only there to catch a file that keeps the reader busy for minutes: no test depends on how fast
/// the machine is.
const HANGS: Duration = Duration::from_secs(60);

type Outcome = Result<(u32, u32, u32), MediaError>;

/// Decodes `bytes` and checks what must hold for any file whatever: no panic, no hang, and an
/// accepted file is inside the limits, with every frame at the size it said.
fn check_under(name: &str, bytes: Vec<u8>, limits: Limits) -> Outcome {
    let started = Instant::now();
    let run = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let mut seen = 0u32;
            let mut wrong_size = false;
            let out = decode_frames(&bytes, &limits, &mut |canvas, frame, _| {
                seen += 1;
                wrong_size |= frame.dimensions() != (canvas.width, canvas.height);
                Ok(())
            });
            (out, seen, wrong_size)
        })
        .unwrap()
        .join();
    let took = started.elapsed();
    let Ok((out, seen, wrong_size)) = run else {
        panic!("{name}: panicked");
    };
    assert!(took < HANGS, "{name}: took {took:?}");
    // A panic inside the decoding thread is caught there and comes back as this error.
    assert!(
        !matches!(&out, Err(MediaError::Invalid(why)) if why == "the AVIF decoder gave up"),
        "{name}: panicked while decoding"
    );
    assert!(
        !wrong_size,
        "{name}: a frame has another size than the canvas"
    );
    assert!(seen <= limits.max_frames, "{name}: {seen} frames");
    let (canvas, frames) = out?;
    assert_eq!(frames, seen, "{name}: frame count");
    assert!(
        (1..=limits.max_side).contains(&canvas.width)
            && (1..=limits.max_side).contains(&canvas.height),
        "{name}: {}x{}",
        canvas.width,
        canvas.height
    );
    let pixels = u64::from(canvas.width) * u64::from(canvas.height) * u64::from(frames);
    assert!(pixels <= limits.max_total_pixels, "{name}: {pixels} px");
    Ok((canvas.width, canvas.height, frames))
}

fn check(name: &str, bytes: Vec<u8>) -> Outcome {
    check_under(name, bytes, Limits::builtin_paint())
}

#[track_caller]
fn refused(name: &str, bytes: Vec<u8>) -> MediaError {
    match check(name, bytes) {
        Ok(out) => panic!("{name}: accepted as {out:?}"),
        Err(err) => err,
    }
}

/// Refused by the look at the tables that comes before the parser, so nothing was built from them.
#[track_caller]
fn refused_by_its_tables(name: &str, bytes: Vec<u8>) {
    let err = refused(name, bytes);
    let early = match &err {
        MediaError::Invalid(why) => why == "the AVIF's tables don't add up",
        MediaError::TooLarge(why) => why.starts_with("Animation exceeds the limit of"),
        _ => false,
    };
    assert!(early, "{name}: {err:?}");
}

// Writing boxes.

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(body.len() + 8)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn full(kind: &[u8; 4], version: u8, flags: u8, body: &[u8]) -> Vec<u8> {
    let mut b = vec![version, 0, 0, flags];
    b.extend_from_slice(body);
    bx(kind, &b)
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn len32(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap()
}

/// The start of every box in `bytes[from..to]`, going into the boxes that hold boxes.
fn boxes(bytes: &[u8], from: usize, to: usize, out: &mut Vec<(usize, [u8; 4])>) {
    let mut at = from;
    while at + 8 <= to {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().unwrap();
        out.push((at, kind));
        let end = (at + size.max(8)).min(to);
        let inside = match &kind {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"iprp" | b"ipco" | b"edts" => 8,
            b"meta" | b"iref" => 12,
            b"iinf" => 14,
            b"stsd" => 16,
            b"av01" if from != 0 => 86,
            _ => 0,
        };
        if inside > 0 {
            boxes(bytes, at + inside, end, out);
        }
        at = end;
    }
}

fn all_boxes(bytes: &[u8]) -> Vec<(usize, [u8; 4])> {
    let mut out = Vec::new();
    boxes(bytes, 0, bytes.len(), &mut out);
    out
}

/// Where the first box of a kind starts.
#[track_caller]
fn find(bytes: &[u8], kind: &[u8; 4]) -> usize {
    all_boxes(bytes)
        .iter()
        .find(|(_, k)| k == kind)
        .map(|(at, _)| *at)
        .unwrap()
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

// Real AV1 pictures to put in the boxes.

fn picture(width: u32, height: u32, step: u32, alpha: bool) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let a = if alpha {
            ((x + step) * 7 % 256) as u8
        } else {
            255
        };
        Rgba([
            (x * 5 % 256) as u8,
            (y * 9 % 256) as u8,
            (step * 40 % 256) as u8,
            a,
        ])
    })
}

struct Sample {
    colour: Vec<u8>,
    alpha: Vec<u8>,
}

/// An animated AVIF as our own encoder writes it.
fn animation(width: u32, height: u32, frames: u32) -> Vec<u8> {
    let mut encoder = AvisEncoder::new(width, height, 60.0, 10).unwrap();
    for step in 0..frames {
        encoder
            .add_frame(&picture(width, height, step, true), 100)
            .unwrap();
    }
    encoder.finish(None).unwrap().bytes
}

fn samples(file: &[u8]) -> Vec<Sample> {
    let parsed = AvifParser::from_bytes(file).unwrap();
    parsed
        .frames()
        .map(|frame| {
            let frame = frame.unwrap();
            Sample {
                colour: frame.data.to_vec(),
                alpha: frame.alpha_data.unwrap().to_vec(),
            }
        })
        .collect()
}

/// 32×24, 4 frames, with alpha.
fn moving() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| animation(32, 24, 4))
}

/// 32×24 with alpha, written by `ravif` as our still files are.
fn still() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| {
        let picture = picture(32, 24, 1, true);
        let pixels: Vec<ravif::RGBA8> = picture
            .pixels()
            .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
            .collect();
        ravif::Encoder::new()
            .with_quality(60.0)
            .with_speed(10)
            .encode_rgba(ravif::Img::new(&pixels[..], 32, 24))
            .unwrap()
            .avif_file
    })
}

/// One key frame of its size: colour and alpha.
fn key(width: u32, height: u32) -> Sample {
    samples(&animation(width, height, 2)).swap_remove(0)
}

fn av1c(mono: bool) -> Vec<u8> {
    bx(b"av1C", &[0x81, 0, if mono { 0x1c } else { 0x0c }, 0])
}

// A still file, box by box.

struct Item {
    id: u16,
    kind: [u8; 4],
    data: Vec<u8>,
    /// Which properties (from 1) it has.
    props: Vec<u8>,
}

struct Still {
    items: Vec<Item>,
    refs: Vec<([u8; 4], u16, Vec<u16>)>,
    props: Vec<Vec<u8>>,
    /// More boxes at the end of `meta`.
    extra: Vec<u8>,
    /// How often each item's one extent is listed.
    extents: u16,
    /// The extent covers all of `mdat` instead of the item's own bytes.
    whole: bool,
}

fn ispe(width: u32, height: u32) -> Vec<u8> {
    full(b"ispe", 0, 0, &words(&[width, height]))
}

const ALPHA_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";

impl Still {
    fn new(width: u32, height: u32, colour: Vec<u8>) -> Self {
        Self {
            items: vec![Item {
                id: 1,
                kind: *b"av01",
                data: colour,
                props: vec![1, 2],
            }],
            refs: Vec::new(),
            props: vec![ispe(width, height), av1c(false)],
            extra: Vec::new(),
            extents: 1,
            whole: false,
        }
    }

    fn with_alpha(mut self, width: u32, height: u32, alpha: Vec<u8>) -> Self {
        let first = u8::try_from(self.props.len()).unwrap() + 1;
        self.props.push(ispe(width, height));
        self.props.push(av1c(true));
        self.props.push(full(b"auxC", 0, 0, ALPHA_URN));
        self.items.push(Item {
            id: 100,
            kind: *b"av01",
            data: alpha,
            props: vec![first, first + 1, first + 2],
        });
        self.refs.push((*b"auxl", 100, vec![1]));
        self
    }

    /// A grid of `rows`×`columns` tiles that all are `tile`.
    fn grid(width: u32, height: u32, (rows, columns): (u8, u8), tile: &[u8], side: u32) -> Self {
        let mut descriptor = vec![0, 1, rows.wrapping_sub(1), columns.wrapping_sub(1)];
        descriptor.extend(words(&[width, height]));
        let mut file = Self::new(width, height, descriptor);
        file.items[0].kind = *b"grid";
        file.items[0].props = vec![1];
        file.props.push(ispe(side, side));
        let count = u16::from(rows) * u16::from(columns);
        for id in 2..count + 2 {
            file.items.push(Item {
                id,
                kind: *b"av01",
                data: tile.to_vec(),
                props: vec![3, 2],
            });
        }
        file.refs.push((*b"dimg", 1, (2..count + 2).collect()));
        file
    }

    fn meta(&self, base: u32) -> Vec<u8> {
        let count = u16::try_from(self.items.len()).unwrap().to_be_bytes();
        let all: u32 = self.items.iter().map(|i| len32(&i.data)).sum();
        let mut iloc = vec![0x44, 0];
        iloc.extend(count);
        let mut at = base;
        for item in &self.items {
            iloc.extend(item.id.to_be_bytes());
            iloc.extend([0, 0]);
            iloc.extend(self.extents.to_be_bytes());
            let place = if self.whole {
                [base, all]
            } else {
                [at, len32(&item.data)]
            };
            for _ in 0..self.extents {
                iloc.extend(words(&place));
            }
            at += len32(&item.data);
        }
        let mut iinf = count.to_vec();
        for item in &self.items {
            let mut infe = item.id.to_be_bytes().to_vec();
            infe.extend([0, 0]);
            infe.extend(item.kind);
            infe.push(0);
            iinf.extend(full(b"infe", 2, 0, &infe));
        }
        let mut iref = Vec::new();
        for (kind, from, to) in &self.refs {
            let mut body = from.to_be_bytes().to_vec();
            body.extend(u16::try_from(to.len()).unwrap().to_be_bytes());
            body.extend(to.iter().flat_map(|id| id.to_be_bytes()));
            iref.extend(bx(kind, &body));
        }
        let mut ipma = u32::from(u16::from_be_bytes(count)).to_be_bytes().to_vec();
        for item in &self.items {
            ipma.extend(item.id.to_be_bytes());
            ipma.push(u8::try_from(item.props.len()).unwrap());
            ipma.extend(&item.props);
        }
        let mut hdlr = vec![0; 4];
        hdlr.extend(b"pict");
        hdlr.extend([0; 13]);
        let body = [
            full(b"hdlr", 0, 0, &hdlr),
            full(b"pitm", 0, 0, &[0, 1]),
            full(b"iloc", 0, 0, &iloc),
            full(b"iinf", 0, 0, &iinf),
            full(b"iref", 0, 0, &iref),
            bx(
                b"iprp",
                &[
                    bx(b"ipco", &self.props.concat()),
                    full(b"ipma", 0, 0, &ipma),
                ]
                .concat(),
            ),
            self.extra.clone(),
        ]
        .concat();
        full(b"meta", 0, 0, &body)
    }

    fn write(&self) -> Vec<u8> {
        let ftyp = bx(b"ftyp", b"avif\0\0\0\0avifmif1miaf");
        let base = len32(&ftyp) + len32(&self.meta(0)) + 8;
        let data: Vec<u8> = self.items.iter().flat_map(|i| i.data.clone()).collect();
        [ftyp, self.meta(base), bx(b"mdat", &data)].concat()
    }
}

// An animation, box by box, with tables that may say anything.

#[derive(Clone)]
struct Track {
    width: u16,
    height: u16,
    timescale: u32,
    samples: Vec<Vec<u8>>,
    stts: Vec<u32>,
    /// `stsz` after its version: the size for all, the count, then sizes. `None`: the true ones.
    stsz: Option<Vec<u32>>,
    stsc: Vec<u32>,
    /// `stco` offsets; `None`: the true ones, a chunk per sample.
    stco: Option<Vec<u32>>,
    /// Boxes put first in `stbl`.
    first: Vec<u8>,
}

impl Track {
    fn new(width: u16, height: u16, samples: Vec<Vec<u8>>) -> Self {
        let count = u32::try_from(samples.len()).unwrap();
        Self {
            width,
            height,
            timescale: 1000,
            samples,
            stts: vec![count, 100],
            stsz: None,
            stsc: vec![1, 1, 1],
            stco: None,
            first: Vec::new(),
        }
    }

    fn write(&self, id: u32, aux_of: Option<u32>, at: &mut u32) -> Vec<u8> {
        let counted = |values: &[u32], each: usize| {
            let mut out = words(&[u32::try_from(values.len() / each).unwrap()]);
            out.extend(words(values));
            out
        };
        let sizes: Vec<u32> = self.samples.iter().map(|s| len32(s)).collect();
        let mut offsets = Vec::new();
        for size in &sizes {
            offsets.push(*at);
            *at += size;
        }
        let stsz = self.stsz.clone().unwrap_or_else(|| {
            [vec![0, u32::try_from(sizes.len()).unwrap()], sizes.clone()].concat()
        });
        let mut entry = vec![0; 24];
        entry.extend(self.width.to_be_bytes());
        entry.extend(self.height.to_be_bytes());
        entry.extend([0; 50]);
        entry.extend(av1c(aux_of.is_some()));
        let stbl = [
            self.first.clone(),
            full(b"stsd", 0, 0, &[words(&[1]), bx(b"av01", &entry)].concat()),
            full(b"stts", 0, 0, &counted(&self.stts, 2)),
            full(b"stsc", 0, 0, &counted(&self.stsc, 3)),
            full(b"stsz", 0, 0, &words(&stsz)),
            full(
                b"stco",
                0,
                0,
                &counted(self.stco.as_deref().unwrap_or(&offsets), 1),
            ),
        ]
        .concat();
        let mut hdlr = vec![0; 4];
        hdlr.extend(if aux_of.is_some() { b"auxv" } else { b"pict" });
        hdlr.extend([0; 13]);
        let mdia = [
            full(b"mdhd", 0, 0, &words(&[0, 0, self.timescale, 0, 0])),
            full(b"hdlr", 0, 0, &hdlr),
            bx(b"minf", &bx(b"stbl", &stbl)),
        ]
        .concat();
        let mut tkhd = words(&[0, 0, id, 0, 0]);
        tkhd.extend([0; 52]);
        tkhd.extend(words(&[
            u32::from(self.width) << 16,
            u32::from(self.height) << 16,
        ]));
        let tref = aux_of.map_or(Vec::new(), |of| bx(b"tref", &bx(b"auxl", &words(&[of]))));
        bx(
            b"trak",
            &[full(b"tkhd", 0, 3, &tkhd), tref, bx(b"mdia", &mdia)].concat(),
        )
    }
}

/// The tracks as a file: the first is the colour, the others its alpha.
fn sequence(tracks: &[Track]) -> Vec<u8> {
    let ftyp = bx(b"ftyp", b"avis\0\0\0\0avisavifmsf1miaf");
    let moov = |base: u32| {
        let mut at = base;
        let mut body = full(
            b"mvhd",
            0,
            0,
            &[words(&[0, 0, 1000, 0]), vec![0; 80]].concat(),
        );
        for (id, track) in (1..).zip(tracks) {
            body.extend(track.write(id, (id > 1).then_some(1), &mut at));
        }
        bx(b"moov", &body)
    };
    let base = len32(&ftyp) + len32(&moov(0)) + 8;
    let data: Vec<u8> = tracks.iter().flat_map(|t| t.samples.concat()).collect();
    [ftyp, moov(base), bx(b"mdat", &data)].concat()
}

fn colour_track() -> Track {
    let samples = samples(moving()).into_iter().map(|s| s.colour).collect();
    Track::new(32, 24, samples)
}

fn alpha_track() -> Track {
    let samples = samples(moving()).into_iter().map(|s| s.alpha).collect();
    Track::new(32, 24, samples)
}

/// A small fixed random number generator (SplitMix64).
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % end as u64) as usize
    }
}

/// The files the other tests damage are fine to begin with, so a refusal means something.
#[test]
fn the_undamaged_files_are_read() {
    assert_eq!(check("still", still().to_vec()), Ok((32, 24, 1)));
    assert_eq!(check("moving", moving().to_vec()), Ok((32, 24, 4)));
    let one = key(32, 24);
    let built = Still::new(32, 24, one.colour).with_alpha(32, 24, one.alpha);
    assert_eq!(check("built still", built.write()), Ok((32, 24, 1)));
    let built = sequence(&[colour_track(), alpha_track()]);
    assert_eq!(check("built sequence", built), Ok((32, 24, 4)));
}

#[test]
fn a_file_cut_short_anywhere_is_refused_or_read() {
    for (name, file) in [("still", still()), ("moving", moving())] {
        let mut cuts: Vec<usize> = all_boxes(file)
            .iter()
            .flat_map(|(at, _)| [*at, at + 4, at + 8, at + 9, at + 12])
            .collect();
        cuts.extend((0..file.len()).step_by(37));
        cuts.extend(file.len() - 3..file.len());
        cuts.sort_unstable();
        cuts.dedup();
        for cut in cuts.into_iter().filter(|cut| *cut < file.len()) {
            let _ = check(&format!("{name} cut at {cut}"), file[..cut].to_vec());
        }
        refused(name, file[..file.len() - 1].to_vec());
    }
}

#[test]
fn flipped_bits_never_panic() {
    for (name, file, rounds) in [("still", still(), 1000), ("moving", moving(), 1000)] {
        for seed in 0..rounds {
            let mut random = Random(seed);
            let mut bytes = file.to_vec();
            for _ in 0..=random.below(3) {
                let at = random.below(bytes.len());
                bytes[at] ^= 1 << random.below(8);
            }
            let _ = check(&format!("{name}, seed {seed}"), bytes);
        }
    }
}

/// The same, only in the coded pictures, where flips get past the container.
#[test]
fn damaged_av1_never_panics() {
    let one = key(32, 24);
    for seed in 0..1000 {
        let mut random = Random(seed ^ 0xa1);
        let mut colour = one.colour.clone();
        for _ in 0..=random.below(6) {
            let at = random.below(colour.len());
            colour[at] = random.below(256) as u8;
        }
        if random.below(4) == 0 {
            colour.truncate(random.below(colour.len()));
        }
        let _ = check(&format!("seed {seed}"), Still::new(32, 24, colour).write());
    }
}

/// Every 32-bit field near the start of every box set to the values that overflow sums.
fn lie_in_every_field(name: &str, file: &[u8]) {
    for (at, kind) in all_boxes(file) {
        let kind = String::from_utf8_lossy(&kind).into_owned();
        for field in (0..36)
            .step_by(4)
            .filter(|f| *f != 4 && at + f + 4 <= file.len())
        {
            for value in [0, 1, 0x7fff_ffff, u32::MAX] {
                let mut bytes = file.to_vec();
                put32(&mut bytes, at + field, value);
                let _ = check(&format!("{name}: {kind} at {at}+{field} = {value}"), bytes);
            }
        }
    }
}

#[test]
fn every_size_and_count_of_a_still_may_lie() {
    lie_in_every_field("still", still());
}

#[test]
fn every_size_and_count_of_an_animation_may_lie() {
    lie_in_every_field("moving", moving());
}

#[test]
fn a_header_with_too_many_pixels_is_refused_before_decoding() {
    let one = key(32, 24);
    for (w, h) in [
        (u32::MAX, u32::MAX),
        (65_536, 65_536),
        (4097, 24),
        (0, 24),
        (32, 0),
    ] {
        refused(
            &format!("ispe {w}x{h}"),
            Still::new(w, h, one.colour.clone()).write(),
        );
    }
    let mut track = colour_track();
    (track.width, track.height) = (u16::MAX, u16::MAX);
    refused("stsd 65535x65535", sequence(&[track]));
}

/// The coded picture is another size than the container says: bigger, smaller, or only the alpha.
#[test]
fn coded_sizes_must_match_the_container() {
    let (small, big) = (key(32, 24), key(64, 48));
    refused("bigger", Still::new(32, 24, big.colour.clone()).write());
    refused("smaller", Still::new(64, 48, small.colour.clone()).write());
    let alpha = Still::new(32, 24, small.colour.clone());
    refused(
        "alpha bigger",
        alpha.with_alpha(32, 24, big.alpha.clone()).write(),
    );
    let alpha = Still::new(32, 24, small.colour.clone());
    refused(
        "alpha says bigger",
        alpha.with_alpha(64, 48, big.alpha.clone()).write(),
    );

    let mut track = colour_track();
    track.samples[2] = big.colour;
    refused("size changes midway", sequence(&[track]));
    let mut alpha = alpha_track();
    alpha.samples[2] = big.alpha;
    refused(
        "alpha size changes midway",
        sequence(&[colour_track(), alpha]),
    );
}

#[test]
fn an_alpha_track_with_other_frames_is_refused_or_read() {
    for keep in [1, 3] {
        let mut alpha = alpha_track();
        alpha.samples.truncate(keep);
        alpha.stts = vec![u32::try_from(keep).unwrap(), 100];
        let _ = check(
            &format!("{keep} alpha frames"),
            sequence(&[colour_track(), alpha]),
        );
    }
    let mut colour = colour_track();
    colour.samples.truncate(2);
    colour.stts = vec![2, 100];
    let _ = check("more alpha frames", sequence(&[colour, alpha_track()]));
}

#[test]
fn odd_times_are_refused_or_read() {
    for (name, timescale, stts) in [
        ("timescale 0", 0, vec![4, 100]),
        ("no time", 1000, vec![4, 0]),
        ("timescale at its most", u32::MAX, vec![4, 1]),
        ("very long", 1, vec![4, u32::MAX]),
        ("no entries", 1000, vec![]),
        ("too few", 1000, vec![1, 100]),
        ("too many", 1000, vec![u32::MAX, 100]),
        ("empty runs", 1000, vec![0, 1, 0, 1, 4, 100]),
    ] {
        let mut track = colour_track();
        track.timescale = timescale;
        track.stts = stts;
        let out = check(name, sequence(&[track]));
        if name == "very long" {
            assert!(
                matches!(out, Err(MediaError::TooLarge(_))),
                "{name}: {out:?}"
            );
        }
    }
}

/// Tables a few bytes long that ask for millions of samples, or for a walk over the whole file
/// for every entry. The reader's own limits come after it has built the tables.
#[test]
fn lying_sample_tables_are_refused_before_parsing() {
    // 4M samples of a byte, 32 MB of offsets for each track.
    let mut track = colour_track();
    track.stsz = Some(vec![1, 4 << 20]);
    track.stsc = vec![1, u32::MAX, 1];
    refused_by_its_tables(
        "a constant size for 4M samples",
        sequence(&vec![track.clone(); 4]),
    );
    // The same table in the unread tail of another box.
    let mut hidden = colour_track();
    let tail = full(b"stsz", 0, 0, &words(&[1, 4 << 20]));
    hidden.first = full(b"stts", 0, 0, &[words(&[0]), tail].concat());
    refused_by_its_tables("a table in another's tail", sequence(&[hidden]));
    // Chunks without samples, walked once for every entry.
    let mut track = colour_track();
    track.stsc = [1, 0, 1, u32::MAX, 0, 1].repeat(4000);
    track.stco = Some(vec![0; 40_000]);
    refused_by_its_tables("empty chunks", sequence(&[track]));
    // Runs of no samples, walked once for every frame.
    let mut track = colour_track();
    track.stts = [vec![0; 400_000], vec![4, 100]].concat();
    refused_by_its_tables("empty runs", sequence(&[track]));
    for (name, stsz, stco) in [
        ("sizes past the end", Some(vec![u32::MAX, 4]), None),
        ("offsets past the end", None, Some(vec![u32::MAX; 4])),
        ("no samples", Some(vec![0, 0]), None),
        ("no chunks", None, Some(vec![])),
    ] {
        let mut track = colour_track();
        track.stsz = stsz;
        track.stco = stco;
        refused(name, sequence(&[track]));
    }
}

/// Extents that repeat the whole file, and properties cloned for each association.
#[test]
fn metadata_that_multiplies_is_refused_before_parsing() {
    let one = key(32, 24);
    let mut file = Still::grid(64, 64, (2, 2), &one.colour, 32);
    // 4000 extents of 100 kB each: 400 MB to copy from a 130 kB file.
    file.items[1].data = vec![0; 100_000];
    file.extents = 4000;
    file.whole = true;
    refused_by_its_tables("a grid of the whole file, 4000 times", file.write());

    let mut file = Still::new(32, 24, one.colour);
    file.props
        .push(bx(b"colr", &[b"prof".to_vec(), vec![0; 100_000]].concat()));
    file.items[0].props.extend([3; 200]);
    // A second item list repeats them: 200 × 20 × 100 kB.
    for id in 2..22 {
        file.items.push(Item {
            id,
            kind: *b"av01",
            data: vec![0],
            props: vec![3; 200],
        });
    }
    refused_by_its_tables("a colour profile 4000 times", file.write());
}

#[test]
fn extents_out_of_the_file_or_overlapping_are_refused_or_read() {
    let one = key(32, 24);
    let file = Still::new(32, 24, one.colour)
        .with_alpha(32, 24, one.alpha)
        .write();
    // iloc: version and flags, sizes, count, then id, reference, extents, offset, length.
    let item = find(&file, b"iloc") + 8 + 4 + 2 + 2;
    let size = len32(&file);
    for (offset, length) in [
        (0, size),
        (size, 1),
        (size - 1, 2),
        (u32::MAX, u32::MAX),
        (0, 0),
        (size, 0),
        (4, 40),
    ] {
        let mut bytes = file.clone();
        put32(&mut bytes, item + 6, offset);
        put32(&mut bytes, item + 10, length);
        refused(&format!("extent {offset}+{length}"), bytes);
    }
    // Colour and alpha from the same bytes: a picture or an error, both are fine.
    let mut bytes = file.clone();
    bytes.copy_within(item + 6..item + 14, item + 20);
    let _ = check("shared extent", bytes);
}

#[test]
fn boxes_of_impossible_sizes_and_depth_are_refused_or_read() {
    let ftyp = bx(b"ftyp", b"avif\0\0\0\0avifmif1miaf");
    refused("only ftyp", ftyp.clone());
    for kind in [b"meta", b"moov", b"mdat", b"free", b"uuid"] {
        let name = String::from_utf8_lossy(kind).into_owned();
        // A 64-bit size of nearly everything, a size of 0 (to the end), and one of 1 to 7.
        for head in [
            [words(&[1]), kind.to_vec(), vec![0xff; 8]].concat(),
            [words(&[0]), kind.to_vec(), vec![0; 64]].concat(),
            [words(&[7]), kind.to_vec(), vec![0; 64]].concat(),
            [words(&[1]), kind.to_vec(), vec![0; 8]].concat(),
        ] {
            refused(&name, [ftyp.clone(), head].concat());
        }
    }
    // Boxes in boxes, 8 bytes at a time.
    for kind in [b"moov", b"trak", b"meta", b"iprp", b"stbl"] {
        let mut nested = Vec::new();
        for depth in (1..20_000u32).rev() {
            nested.extend(words(&[(20_000 - depth + 1) * 8]));
            nested.extend(kind);
        }
        nested.reverse();
        nested
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .for_each(|b| b.reverse());
        refused("nested", [ftyp.clone(), nested].concat());
    }
}

#[test]
fn grids_that_lie_are_refused() {
    let tile = key(64, 64).colour;
    let good = Still::grid(128, 128, (2, 2), &tile, 64);
    assert_eq!(check("2x2", good.write()), Ok((128, 128, 1)));
    refused(
        "tiles that don't cover it",
        Still::grid(4096, 4096, (2, 2), &tile, 64).write(),
    );
    refused(
        "a grid over the side limit",
        Still::grid(16_384, 16_384, (2, 2), &tile, 64).write(),
    );
    let mut missing = Still::grid(128, 128, (2, 2), &tile, 64);
    missing.refs[0].2.truncate(1);
    refused("missing tiles", missing.write());
    let mut own = Still::grid(128, 128, (2, 2), &tile, 64);
    own.refs.push((*b"dimg", 2, vec![1]));
    let _ = check("a tile made of its grid", own.write());
    refused(
        "4000 tiles",
        Still::grid(4096, 4096, (80, 50), &tile, 64).write(),
    );
}

#[test]
fn payloads_that_arent_one_av1_picture_are_refused() {
    let one = key(32, 24);
    for (name, data) in [
        ("empty", vec![]),
        ("zeros", vec![0; 500]),
        ("ones", vec![0xff; 500]),
        (
            "jpeg",
            [&[0xff, 0xd8, 0xff, 0xe0][..], &[0x55; 500]].concat(),
        ),
        ("hevc", [&[0, 0, 0, 1, 0x40, 1][..], &[0x2a; 500]].concat()),
        // Obus with a length past the end and a length that never ends.
        ("obu length", vec![0x0a, 0xff, 0xff, 0xff, 0xff, 0x7f]),
        (
            "leb128",
            vec![0x0a, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
        ),
        ("temporal delimiters", [0x12, 0].repeat(50_000)),
    ] {
        refused(name, Still::new(32, 24, data.clone()).write());
        let mut track = colour_track();
        track.samples[1] = data;
        refused(&format!("{name}, midway"), sequence(&[track]));
    }
    // An HEIC file that only calls itself AVIF.
    let mut heic = Still::new(32, 24, vec![0x2a; 500]);
    heic.items[0].kind = *b"hvc1";
    refused("heic", heic.write());
    // One sample that holds the same picture 2000 times.
    refused(
        "many in one",
        Still::new(32, 24, one.colour.repeat(2000)).write(),
    );
    let mut track = colour_track();
    track.samples[0] = one.colour.repeat(2000);
    refused("many in one sample", sequence(&[track]));
}

#[test]
fn the_frame_limits_hold_before_decoding() {
    let mut track = colour_track();
    let first = track.samples[0].clone();
    track.samples = vec![first; 501];
    track.stts = vec![501, 10];
    let err = refused("501 frames", sequence(&[track.clone()]));
    assert!(matches!(err, MediaError::TooLarge(_)), "{err:?}");
    track.samples.truncate(120);
    track.stts = vec![120, 100];
    let err = refused("12 seconds", sequence(&[track]));
    assert!(matches!(err, MediaError::TooLarge(_)), "{err:?}");
}

/// Splits a sample into its OBUs, header and length included.
fn obus(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let (mut pos, mut size, mut shift) = (at + 1, 0, 0);
        loop {
            size |= usize::from(data[pos] & 0x7f) << shift;
            shift += 7;
            pos += 1;
            if data[pos - 1] & 0x80 == 0 {
                break;
            }
        }
        out.push(&data[at..pos + size]);
        at = pos + size;
    }
    out
}

/// Pictures that are decoded but never shown cost time that no frame count tells.
#[test]
fn a_flood_of_hidden_pictures_is_refused() {
    let mut track = colour_track();
    let parts = obus(&track.samples[1]);
    // A whole frame (type 6) whose header says that it isn't shown.
    let hidden = parts
        .iter()
        .find(|obu| obu[0] >> 3 & 15 == 6 && obu[2] & 0x90 == 0)
        .unwrap();
    let flood = [&hidden.repeat(1000)[..], &track.samples[1]].concat();
    track.samples[1] = flood;
    refused("1000 hidden pictures", sequence(&[track]));
}

/// The heaviest files that are accepted, for a look by hand (in release):
/// `cargo test --release -p cyex-tv-media --test avif_hostile -- --ignored --nocapture`.
/// The peak is the whole process's so far, on Linux only.
#[test]
#[ignore = "a measurement, not a check"]
fn how_heavy_accepted_files_are() {
    let (emote, paint) = (Limits::emote(), Limits::builtin_paint());
    for (side, count, limits) in [
        (512u16, 500, paint),
        (1000, 131, paint),
        (1000, 1000, emote),
        (2048, 31, paint),
        (4096, 7, paint),
    ] {
        // 7 frames, coded once and repeated.
        let group = samples(&animation(side.into(), side.into(), 7));
        let track = |alpha: bool| {
            let samples = group
                .iter()
                .cycle()
                .take(count)
                .map(|s| if alpha { &s.alpha } else { &s.colour }.clone())
                .collect();
            let mut track = Track::new(side, side, samples);
            track.stts[1] = 20;
            track
        };
        let file = sequence(&[track(false), track(true)]);
        let started = Instant::now();
        let out = probe(&file, &limits).map(|p| p.frames);
        let took = started.elapsed();
        let peak = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM"))
                    .map(str::to_owned)
            });
        println!(
            "{side}x{side}, {count} frames, {} B: {out:?} in {took:?}, {peak:?}",
            file.len()
        );
    }
}
