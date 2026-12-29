//! What an upload holds, checked against the limits before anything is decoded in full.
//!
//! ffprobe lists the packets (their times, not their pictures), so length and frame count come
//! from the file's contents and not from a number in its header. The conversion stops at the
//! same limits by itself, in case a file lies here too.

use std::path::Path;
use std::time::Duration;

use cyex_tv_shared::offline_screens::{
    MAX_FPS, MAX_HEIGHT, MAX_SOURCE_DURATION_MS, MAX_WIDTH, MIN_DURATION_MS, MIN_HEIGHT, MIN_WIDTH,
    failure,
};
use serde::Deserialize;

use crate::run::{self, Budget, RunError, Tools};
use crate::sniff::Format;
use crate::{Failure, INPUT, sandbox};

/// The most frames a clip may have: 15.5 seconds at 240 a second, as phones record slow motion.
pub const MAX_FRAMES: usize = 3720;
/// The most pixels a clip may have in all its frames: 16 seconds of 3840x2160 at 60 a second.
/// More would keep the decoder busy for longer than a job may take.
pub const MAX_PIXELS: u64 = 3840 * 2160 * 60 * 16;
/// The most pixels ffmpeg may make room for in one frame: 3840x2160 and its padding.
pub const MAX_FRAME_PIXELS: u32 = 4096 * 2304;
/// Clips under this many frames a second are played at 30: a slow grid would shift the frames
/// of a GIF whose delays differ.
const MIN_STEADY_FPS: f64 = 10.0;
/// A faster clip is played at a half or a third of its rate, when that leaves this many.
const MIN_DIVIDED_FPS: f64 = 23.0;

/// The hidden subcommand that prints the width and height of the picture [`INPUT`] in the working
/// folder.
pub const SIZE_COMMAND: &str = "picture-size";

/// A frame rate as ffmpeg writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

impl Rate {
    pub const MAX: Self = Self {
        num: MAX_FPS,
        den: 1,
    };

    pub fn per_second(self) -> f64 {
        f64::from(self.num) / f64::from(self.den.max(1))
    }

    fn parse(text: &str) -> Option<Self> {
        let (num, den) = text.split_once('/')?;
        let rate = Self {
            num: num.parse().ok()?,
            den: den.parse().ok()?,
        };
        (rate.num > 0 && rate.den > 0).then_some(rate)
    }
}

impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// An upload within the limits.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub format: Format,
    /// The picture stream's number in the file.
    pub stream: u32,
    /// As shown: upright, with square pixels.
    pub width: u32,
    pub height: u32,
    /// `None` for a still.
    pub clip: Option<Clip>,
    pub alpha: bool,
    /// A decoder to ask for, where the usual one drops the transparency.
    pub decoder: Option<&'static str>,
    pub hdr: Option<Hdr>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub duration_ms: u32,
    /// The rate of the files made.
    pub rate: Rate,
}

/// A high dynamic range transfer curve, by ffmpeg's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hdr {
    Pq,
    Hlg,
}

impl Hdr {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pq => "smpte2084",
            Self::Hlg => "arib-std-b67",
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Report {
    #[serde(default)]
    streams: Vec<Stream>,
    #[serde(default)]
    packets: Vec<Packet>,
}

#[derive(Debug, Default, Deserialize)]
struct Stream {
    index: u32,
    codec_name: Option<String>,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    sample_aspect_ratio: Option<String>,
    pix_fmt: Option<String>,
    color_transfer: Option<String>,
    r_frame_rate: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Debug, Default, Deserialize)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Debug, Default, Deserialize)]
struct Tags {
    #[serde(alias = "ALPHA_MODE")]
    alpha_mode: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct Packet {
    stream_index: u32,
    pts_time: Option<String>,
    duration_time: Option<String>,
    #[serde(default)]
    flags: String,
}

/// Arguments that open the upload: one reader, local files, a frame size cap.
fn open_args(format: Format) -> Vec<String> {
    [
        "-protocol_whitelist",
        "file",
        "-max_pixels",
        &MAX_FRAME_PIXELS.to_string(),
        "-f",
        format.demuxer(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// [`open_args`] and the upload's name, for a full decode: only a few decoders on top.
pub fn input_args(format: Format, decoder: Option<&str>) -> Vec<String> {
    let mut args = open_args(format);
    args.extend(["-codec_whitelist", format.decoders()].map(str::to_owned));
    if let Some(decoder) = decoder {
        args.extend(["-c:v".to_owned(), decoder.to_owned()]);
    }
    args.extend(["-i".to_owned(), INPUT.to_owned()]);
    args
}

/// Reads the upload in `folder` and checks it against the limits.
pub async fn probe(tools: &Tools, folder: &Path, format: Format) -> Result<Source, Failure> {
    if !format.is_video() {
        // The header alone, by our own reader: ffmpeg says nothing about a picture it refuses
        // to make room for.
        let (width, height) = picture_size(tools, folder).await?;
        check_size(width, height)?;
    }
    let mut args: Vec<String> = [
        "-hide_banner",
        "-v",
        "error",
        "-print_format",
        "json",
        "-select_streams",
        "v",
        "-show_packets",
        "-show_streams",
        "-show_entries",
        "stream=index,codec_name,width,height,sample_aspect_ratio,pix_fmt,color_transfer,\
         r_frame_rate:stream_disposition=attached_pic:stream_tags=alpha_mode:\
         stream_side_data=rotation:packet=stream_index,pts_time,duration_time,flags",
        "-read_intervals",
        &format!("%+#{}", MAX_FRAMES + 1),
    ]
    .map(str::to_owned)
    .to_vec();
    // Without the list of decoders: ffprobe gives up on a file when it may not open every stream,
    // sound included. Our build of it has no others anyway (see the Dockerfile).
    args.extend(open_args(format));
    args.extend(["-i", INPUT].map(str::to_owned));
    let budget = Budget {
        wall: Duration::from_secs(45),
        limits: sandbox::Limits {
            cpu_seconds: 60,
            memory: 2 << 30,
            file_size: 1 << 20,
        },
    };
    let out = answer(run::run(tools, &tools.ffprobe, folder, &args, budget, None).await)?;
    let report: Report =
        serde_json::from_slice(&out).map_err(|_| Failure::file(failure::UNREADABLE))?;
    read(format, &report)
}

/// What a program that only reads the upload said. One that gives up on it means the file is bad.
fn answer(out: Result<Vec<u8>, RunError>) -> Result<Vec<u8>, Failure> {
    match out {
        Ok(out) => Ok(out),
        Err(RunError::Failed { stderr, .. }) => {
            tracing::info!(%stderr, "the upload couldn't be read");
            Err(Failure::file(failure::UNREADABLE))
        }
        Err(RunError::Flooded | RunError::TimedOut) => Err(Failure::file(failure::UNREADABLE)),
        Err(err) => Err(err.into()),
    }
}

/// A picture's size from its header, read by this service's own binary inside the sandbox
/// ([`SIZE_COMMAND`]): this process has the keys, so it doesn't parse the file itself.
async fn picture_size(tools: &Tools, folder: &Path) -> Result<(u32, u32), Failure> {
    let unreadable = || Failure::file(failure::UNREADABLE);
    let Some(own) = &tools.sandbox else {
        // No sandbox on this system; for development only.
        let path = folder.join(INPUT);
        return tokio::task::spawn_blocking(move || size_from_header(&path))
            .await
            .map_err(|err| Failure::Retry(err.to_string()))?
            .ok_or_else(unreadable);
    };
    let budget = Budget {
        wall: Duration::from_secs(20),
        limits: sandbox::Limits {
            cpu_seconds: 10,
            // The JPEG reader takes in the whole file (100 MB at most).
            memory: 512 << 20,
            file_size: 0,
        },
    };
    let args = [SIZE_COMMAND.to_owned()];
    let out = answer(run::run(tools, own, folder, &args, budget, None).await)?;
    std::str::from_utf8(&out)
        .ok()
        .and_then(|text| text.trim().split_once(' '))
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
        .ok_or_else(unreadable)
}

/// The width and height in a picture's header. `None` when it can't be read.
pub fn size_from_header(path: &Path) -> Option<(u32, u32)> {
    let mut reader = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .ok()?;
    // Only the PNG reader keeps to it; the sandbox limits the others.
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    reader.into_dimensions().ok()
}

fn read(format: Format, report: &Report) -> Result<Source, Failure> {
    let unreadable = || Failure::file(failure::UNREADABLE);
    let stream = report
        .streams
        .iter()
        .find(|s| s.disposition.attached_pic == 0)
        .ok_or_else(unreadable)?;
    let codec = stream.codec_name.as_deref().unwrap_or_default();
    if format.is_video() && !matches!(codec, "h264" | "hevc" | "vp8" | "vp9" | "av1") {
        return Err(Failure::file(failure::UNSUPPORTED_FORMAT));
    }
    let (width, height) = shown_size(stream).ok_or_else(unreadable)?;
    // Both the stored and the shown size: stretched pixels must not get around the limit.
    check_largest(stream.width, stream.height)?;
    check_size(width, height)?;

    let times = Times::of(
        report
            .packets
            .iter()
            .filter(|p| p.stream_index == stream.index),
    );
    let clip = match times {
        _ if !format.may_move() => None,
        None if format.is_video() => return Err(unreadable()),
        None => None,
        Some(times) if times.frames == 1 && !format.is_video() => None,
        Some(times) => {
            if times.frames > MAX_FRAMES || times.duration_ms > f64::from(MAX_SOURCE_DURATION_MS) {
                return Err(Failure::file(failure::TOO_LONG));
            }
            if times.duration_ms.round() < f64::from(MIN_DURATION_MS) {
                return Err(Failure::file(failure::TOO_SHORT));
            }
            let pixels = u64::from(stream.width) * u64::from(stream.height) * times.frames as u64;
            if pixels > MAX_PIXELS {
                return Err(Failure::file(failure::TOO_BIG));
            }
            Some(Clip {
                duration_ms: times.duration_ms.round() as u32,
                rate: output_rate(stream.r_frame_rate.as_deref().and_then(Rate::parse), &times),
            })
        }
    };
    let tagged_alpha = stream.tags.alpha_mode.as_deref() == Some("1");
    Ok(Source {
        format,
        stream: stream.index,
        width,
        height,
        clip,
        alpha: tagged_alpha || stream.pix_fmt.as_deref().is_some_and(has_alpha),
        decoder: match (tagged_alpha, codec) {
            (true, "vp8") => Some("libvpx"),
            (true, "vp9") => Some("libvpx-vp9"),
            _ => None,
        },
        hdr: match stream.color_transfer.as_deref() {
            Some("smpte2084") => Some(Hdr::Pq),
            Some("arib-std-b67") => Some(Hdr::Hlg),
            _ => None,
        },
    })
}

/// The size on screen: square pixels, turned as the file says.
fn shown_size(stream: &Stream) -> Option<(u32, u32)> {
    if stream.width == 0 || stream.height == 0 {
        return None;
    }
    let mut width = f64::from(stream.width);
    let height = stream.height;
    if let Some((num, den)) = stream
        .sample_aspect_ratio
        .as_deref()
        .and_then(|v| v.split_once(':'))
        .and_then(|(n, d)| Some((n.parse::<f64>().ok()?, d.parse::<f64>().ok()?)))
        && num > 0.0
        && den > 0.0
    {
        let ratio = num / den;
        // Real files stay well within this; beyond it the shape is nonsense.
        if !(0.25..=4.0).contains(&ratio) {
            return None;
        }
        width *= ratio;
    }
    let width = width.round() as u32;
    let turn = stream
        .side_data_list
        .iter()
        .find_map(|d| d.rotation)
        .unwrap_or(0.0);
    let on_its_side = (turn / 90.0).round() as i64 % 2 != 0;
    Some(if on_its_side {
        (height, width)
    } else {
        (width, height)
    })
}

fn check_largest(width: u32, height: u32) -> Result<(), Failure> {
    if width.max(height) > MAX_WIDTH || width.min(height) > MAX_HEIGHT {
        return Err(Failure::file(failure::TOO_BIG));
    }
    Ok(())
}

fn check_size(width: u32, height: u32) -> Result<(), Failure> {
    check_largest(width, height)?;
    if width.max(height) < MIN_WIDTH || width.min(height) < MIN_HEIGHT {
        return Err(Failure::file(failure::TOO_SMALL));
    }
    Ok(())
}

fn has_alpha(pix_fmt: &str) -> bool {
    [
        "yuva", "gbrap", "rgba", "bgra", "argb", "abgr", "ya8", "ya16", "pal8",
    ]
    .iter()
    .any(|name| pix_fmt.starts_with(name))
}

/// What the packets say about time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Times {
    frames: usize,
    duration_ms: f64,
    /// Every frame lasts as long as the others, give or take the container's rounding.
    steady: bool,
}

impl Times {
    fn of<'a>(packets: impl Iterator<Item = &'a Packet>) -> Option<Self> {
        let ms = |v: &Option<String>| {
            v.as_deref()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .map(|s| s * 1000.0)
        };
        // `D`: in the file, but cut off by its edit list, so never shown.
        let mut shown: Vec<(f64, Option<f64>)> = packets
            .filter(|p| !p.flags.contains('D'))
            .filter_map(|p| Some((ms(&p.pts_time)?, ms(&p.duration_time))))
            .collect();
        shown.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, last) = (shown.first()?, shown.last()?);
        let span = last.0 - first.0;
        let gaps: Vec<f64> = shown.windows(2).map(|w| w[1].0 - w[0].0).collect();
        let mean = if gaps.is_empty() {
            0.0
        } else {
            span / gaps.len() as f64
        };
        let last_lasts = last.1.filter(|d| *d > 0.0).unwrap_or(mean);
        Some(Self {
            frames: shown.len(),
            duration_ms: span + last_lasts,
            steady: gaps.iter().all(|gap| (gap - mean).abs() <= 1.5)
                && (last_lasts - mean).abs() <= 1.5,
        })
    }
}

/// The rate of the files made: the clip's own when it is steady and slow enough, an even part of
/// it when it is faster, else 30.
fn output_rate(declared: Option<Rate>, times: &Times) -> Rate {
    let measured = times.frames as f64 * 1000.0 / times.duration_ms.max(1.0);
    let Some(rate) = declared.filter(|_| times.steady && measured >= MIN_STEADY_FPS) else {
        return Rate::MAX;
    };
    if (rate.per_second() - measured).abs() / measured > 0.02 {
        return Rate::MAX;
    }
    let max = f64::from(MAX_FPS);
    let part = (rate.per_second() / max - 0.001).ceil().max(1.0) as u32;
    let slower = Rate {
        num: rate.num,
        den: rate.den.saturating_mul(part),
    };
    if part > 1 && slower.per_second() < MIN_DIVIDED_FPS {
        return Rate::MAX;
    }
    slower
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packets(times: &[(f64, f64)]) -> Vec<Packet> {
        times
            .iter()
            .map(|(pts, len)| Packet {
                stream_index: 0,
                pts_time: Some(format!("{pts:.6}")),
                duration_time: Some(format!("{len:.6}")),
                flags: "K__".to_owned(),
            })
            .collect()
    }

    fn steady(fps: f64, seconds: f64) -> Vec<Packet> {
        let n = (fps * seconds).round() as usize;
        packets(
            &(0..n)
                .map(|i| (i as f64 / fps, 1.0 / fps))
                .collect::<Vec<_>>(),
        )
    }

    fn stream(width: u32, height: u32, rate: &str) -> Stream {
        Stream {
            codec_name: Some("h264".to_owned()),
            width,
            height,
            pix_fmt: Some("yuv420p".to_owned()),
            r_frame_rate: Some(rate.to_owned()),
            ..Stream::default()
        }
    }

    fn check(stream: Stream, packets: Vec<Packet>) -> Result<Source, &'static str> {
        read(
            Format::Mov,
            &Report {
                streams: vec![stream],
                packets,
            },
        )
        .map_err(|err| match err {
            Failure::File(code) => code,
            other => panic!("{other:?}"),
        })
    }

    #[test]
    fn sizes_are_limited_either_way_round() {
        let size =
            |w, h| check(stream(w, h, "30/1"), steady(30.0, 2.0)).map(|s| (s.width, s.height));
        assert_eq!(size(1280, 720), Ok((1280, 720)));
        assert_eq!(size(720, 1280), Ok((720, 1280)));
        assert_eq!(size(3840, 2160), Ok((3840, 2160)));
        assert_eq!(size(2160, 3840), Ok((2160, 3840)));
        assert_eq!(size(1278, 720), Err("too_small"));
        assert_eq!(size(1280, 718), Err("too_small"));
        assert_eq!(size(3842, 2160), Err("too_big"));
        assert_eq!(size(3000, 3000), Err("too_big"));
        assert_eq!(size(0, 0), Err("unreadable"));
    }

    #[test]
    fn rotation_and_pixel_shape_change_the_size_shown() {
        let mut turned = stream(1920, 1080, "30/1");
        turned.side_data_list = vec![SideData {
            rotation: Some(-90.0),
        }];
        assert_eq!(shown_size(&turned), Some((1080, 1920)));
        turned.side_data_list[0].rotation = Some(180.0);
        assert_eq!(shown_size(&turned), Some((1920, 1080)));
        let mut wide = stream(1440, 1080, "30/1");
        wide.sample_aspect_ratio = Some("4:3".to_owned());
        assert_eq!(shown_size(&wide), Some((1920, 1080)));
        wide.sample_aspect_ratio = Some("1:100".to_owned());
        assert_eq!(shown_size(&wide), None);
        wide.sample_aspect_ratio = Some("0:1".to_owned());
        assert_eq!(shown_size(&wide), Some((1440, 1080)));
    }

    #[test]
    fn length_comes_from_the_packets() {
        let long = |s| {
            check(stream(1280, 720, "30/1"), steady(30.0, s)).map(|v| v.clip.unwrap().duration_ms)
        };
        assert_eq!(long(1.0), Ok(1000));
        assert_eq!(long(15.5), Ok(15_500));
        assert_eq!(long(0.9), Err("too_short"));
        assert_eq!(long(15.6), Err("too_long"));
        // Two frames an hour apart, whatever the header claims.
        let far = packets(&[(0.0, 0.03), (3600.0, 0.03)]);
        assert_eq!(
            check(stream(1280, 720, "30/1"), far).unwrap_err(),
            "too_long"
        );
        // More frames than a real clip has.
        let many = steady(1000.0, 3.8);
        assert_eq!(
            check(stream(1280, 720, "1000/1"), many).unwrap_err(),
            "too_long"
        );
        let heavy = steady(120.0, 15.0);
        assert_eq!(
            check(stream(3840, 2160, "120/1"), heavy).unwrap_err(),
            "too_big"
        );
        // Frames an edit list hides don't count.
        let mut cut = steady(30.0, 20.0);
        for packet in &mut cut[..300] {
            packet.flags = "K_D".to_owned();
        }
        let clip = check(stream(1280, 720, "30/1"), cut).unwrap().clip.unwrap();
        assert_eq!(clip.duration_ms, 10_000);
    }

    #[test]
    fn the_output_keeps_a_steady_rate_up_to_thirty() {
        let rate = |declared: &str, packets: Vec<Packet>| {
            let times = Times::of(packets.iter()).unwrap();
            output_rate(Rate::parse(declared), &times).to_string()
        };
        assert_eq!(rate("30/1", steady(30.0, 2.0)), "30/1");
        assert_eq!(rate("24000/1001", steady(23.976, 2.0)), "24000/1001");
        assert_eq!(rate("30000/1001", steady(29.97, 2.0)), "30000/1001");
        assert_eq!(rate("60/1", steady(60.0, 2.0)), "60/2");
        assert_eq!(rate("60000/1001", steady(59.94, 2.0)), "60000/2002");
        assert_eq!(rate("240/1", steady(240.0, 2.0)), "240/8");
        // A GIF at 33 a second: half would be 17.
        assert_eq!(rate("100/3", steady(33.333, 3.0)), "30/1");
        // Slow, uneven, or a header that says something else.
        assert_eq!(rate("2/1", steady(2.0, 4.0)), "30/1");
        let uneven = packets(&[(0.0, 0.03), (0.03, 0.5), (0.53, 0.03), (0.56, 0.7)]);
        assert_eq!(rate("30/1", uneven), "30/1");
        assert_eq!(rate("90000/1", steady(25.0, 2.0)), "30/1");
        assert_eq!(rate("0/0", steady(25.0, 2.0)), "30/1");
    }

    #[test]
    fn only_known_codecs_and_real_pictures_are_read() {
        let mut other = stream(1280, 720, "30/1");
        other.codec_name = Some("prores".to_owned());
        assert_eq!(
            check(other, steady(30.0, 2.0)).unwrap_err(),
            "unsupported_format"
        );
        // Cover art beside sound is not a video.
        let mut cover = stream(1280, 720, "30/1");
        cover.disposition.attached_pic = 1;
        assert_eq!(check(cover, steady(30.0, 2.0)).unwrap_err(), "unreadable");
        assert_eq!(
            check(stream(1280, 720, "30/1"), vec![]).unwrap_err(),
            "unreadable"
        );
    }
}
