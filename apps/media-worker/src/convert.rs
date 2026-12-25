//! From an upload on disk to the files of an offline screen (ADR 0093): the flash check, one
//! H.264 file per size, the poster and the sheet of frames for staff. No database and no
//! storage here.

use std::path::Path;
use std::time::{Duration, Instant};

use cyex_tv_shared::offline_screens::{
    FRAMES, MAX_DURATION_MS, MAX_FPS, POSTER, TIERS, Tier, failure, video_file,
};
use cyex_tv_storage::files::open_plain;
use tokio::io::AsyncReadExt;
use tokio::sync::watch;

use crate::probe::{self, Clip, Source, input_args};
use crate::run::{self, Budget, Tools};
use crate::sniff::{self, Format};
use crate::{Failure, INPUT, flash, sandbox};

/// How long everything ffmpeg does for one upload may take. Under the job's own 10 minutes, so
/// a file that is too much work fails with a message instead of being tried again.
pub const WORK_TIME: Duration = Duration::from_secs(540);
/// Threads per encoder and decoder: the container has two cores.
const THREADS: &str = "2";
/// Quality of the encoder (lower is better); the rate limits cap what it may cost.
const CRF: &str = "21";
/// The poster fits in this.
const POSTER_BOX: (u32, u32) = (1920, 1080);
/// The sheet staff see: 3x2 frames, each this wide.
const SHEET: (u32, u32) = (3, 2);
const SHEET_WIDTH: u32 = 320;
/// Address space for ffmpeg. A 4K conversion uses about half of it; the container's own limit
/// (2.5 GB of real memory) is the hard one.
const MEMORY: u64 = 4 << 30;

/// How far a conversion is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Checking,
    /// Percent done.
    Converting(u8),
}

/// A file made, in the job's folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    /// The tier of a video; `None` for the pictures.
    pub height: Option<u32>,
    pub bytes: u64,
}

/// Everything known about a finished screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    /// `None` for a still.
    pub duration_ms: Option<u32>,
    pub flash_score: Option<f32>,
    /// Videos largest first, then the pictures.
    pub files: Vec<Made>,
}

impl Screen {
    pub fn flashing(&self) -> bool {
        self.flash_score
            .is_some_and(|score| score >= flash::FLASH_THRESHOLD)
    }
}

/// `width` x `height` fitted inside a box, never enlarged, with even sides (H.264 needs them).
pub fn fit(width: u32, height: u32, (box_w, box_h): (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(box_w) / f64::from(width))
        .min(f64::from(box_h) / f64::from(height))
        .min(1.0);
    let even = |side: u32| ((f64::from(side) * scale / 2.0).round() as u32 * 2).max(2);
    // Rounding up must not leave the box or the source.
    let down = |side: u32, most: u32| if side > most { side - 2 } else { side };
    (
        down(even(width), box_w.min(width)),
        down(even(height), box_h.min(height)),
    )
}

/// The sizes made for a picture: those it reaches in width or height (3840x1600 is 4K too).
pub fn tiers(width: u32, height: u32) -> Vec<Tier> {
    let smallest = TIERS[TIERS.len() - 1].height;
    TIERS
        .into_iter()
        .filter(|t| t.height <= height || t.width <= width || t.height == smallest)
        .collect()
}

struct Work<'a> {
    tools: &'a Tools,
    folder: &'a Path,
    source: &'a Source,
    until: Instant,
}

/// Converts the file named [`INPUT`] in `folder`. The files made are left there.
pub async fn convert(
    tools: &Tools,
    folder: &Path,
    stage: &watch::Sender<Stage>,
) -> Result<Screen, Failure> {
    let until = Instant::now() + WORK_TIME;
    let format = read_format(folder)
        .await?
        .ok_or(Failure::file(failure::UNSUPPORTED_FORMAT))?;
    let source = probe::probe(tools, folder, format).await?;
    tracing::info!(?source, "upload checked");
    let work = Work {
        tools,
        folder,
        source: &source,
        until,
    };
    let Some(clip) = source.clip else {
        stage.send_replace(Stage::Converting(0));
        work.poster(None).await?;
        return Ok(Screen {
            animated: false,
            width: source.width,
            height: source.height,
            duration_ms: None,
            flash_score: None,
            files: vec![work.made(POSTER.to_owned(), None).await?],
        });
    };

    let (score, poster_at) = work.flash_check(clip).await?;
    stage.send_replace(Stage::Converting(0));
    let tiers = tiers(source.width, source.height);
    let sizes: Vec<(u32, u32)> = tiers
        .iter()
        .map(|t| fit(source.width, source.height, (t.width, t.height)))
        .collect();
    let all: u64 = sizes.iter().map(|&(w, h)| pixels(w, h)).sum();
    let length = u64::from(clip.duration_ms.min(MAX_DURATION_MS)).max(1);
    let mut done = 0;
    let mut files = Vec::new();
    for (tier, &(w, h)) in tiers.iter().zip(&sizes) {
        let (made_ms, seen) = watch::channel(0);
        let encode = work.video(clip, *tier, (w, h), &made_ms);
        // The share of this size in all the pixels, for one steadily rising number.
        let report = |ms: u64| {
            let part = done + pixels(w, h) * ms.min(length) / length;
            stage.send_replace(Stage::Converting((part * 98 / all) as u8));
        };
        follow(encode, seen, report).await?;
        done += pixels(w, h);
        files.push(
            work.made(video_file(tier.height), Some(tier.height))
                .await?,
        );
    }
    // The length and frame count of what was really made, whatever the upload said.
    let smallest = video_file(tiers[tiers.len() - 1].height);
    let made = work.measure(&smallest).await?;
    if made.duration_ms < 900 {
        return Err(Failure::file(failure::TOO_SHORT));
    }
    work.poster(Some((clip, poster_at))).await?;
    work.sheet(&smallest, made.frames).await?;
    for name in [POSTER, FRAMES] {
        files.push(work.made(name.to_owned(), None).await?);
    }
    stage.send_replace(Stage::Converting(99));
    Ok(Screen {
        animated: true,
        width: source.width,
        height: source.height,
        duration_ms: Some(made.duration_ms.min(MAX_DURATION_MS)),
        flash_score: Some(score),
        files,
    })
}

fn pixels(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

async fn read_format(folder: &Path) -> Result<Option<Format>, Failure> {
    let mut head = Vec::new();
    tokio::fs::File::open(folder.join(INPUT))
        .await?
        .take(sniff::HEAD as u64)
        .read_to_end(&mut head)
        .await?;
    Ok(sniff::sniff(&head))
}

/// Waits for `work`, calling `report` with each new value of `seen`.
async fn follow<T>(
    work: impl Future<Output = T>,
    mut seen: watch::Receiver<u64>,
    report: impl Fn(u64),
) -> T {
    tokio::pin!(work);
    loop {
        tokio::select! {
            out = &mut work => return out,
            changed = seen.changed() => match changed {
                Ok(()) => {
                    let ms = *seen.borrow_and_update();
                    report(ms);
                }
                Err(_) => return work.await,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Measured {
    frames: u32,
    duration_ms: u32,
}

impl Work<'_> {
    async fn ffmpeg(
        &self,
        input: Vec<String>,
        output: &[&str],
        most_bytes: u64,
        progress: Option<&watch::Sender<u64>>,
    ) -> Result<(), Failure> {
        let mut args: Vec<String> = [
            "-hide_banner",
            "-nostdin",
            "-nostats",
            "-v",
            "error",
            "-y",
            "-filter_threads",
            THREADS,
            "-filter_complex_threads",
            THREADS,
            "-threads",
            THREADS,
        ]
        .map(str::to_owned)
        .to_vec();
        if progress.is_some() {
            args.splice(0..0, ["-progress".to_owned(), "pipe:1".to_owned()]);
        }
        args.extend(input);
        args.extend(output.iter().map(|&a| a.to_owned()));
        run::run(
            self.tools,
            &self.tools.ffmpeg,
            self.folder,
            &args,
            self.budget(most_bytes),
            progress,
        )
        .await?;
        Ok(())
    }

    fn budget(&self, file_size: u64) -> Budget {
        let wall = self.until.saturating_duration_since(Instant::now());
        Budget {
            wall,
            limits: sandbox::Limits {
                // Two cores for the time that is left.
                cpu_seconds: wall.as_secs() * 2 + 1,
                memory: MEMORY,
                file_size,
            },
        }
    }

    fn input(&self) -> Vec<String> {
        input_args(self.source.format, self.source.decoder)
    }

    /// Opaque on black. The size and colours follow.
    fn on_black(&self) -> &'static str {
        if self.source.alpha {
            "format=gbrap,premultiply=inplace=1,format=gbrp,"
        } else {
            ""
        }
    }

    /// Scales to exactly `width` x `height` in ordinary (BT.709, 8-bit) colours. ffmpeg has
    /// turned the picture upright before.
    fn picture(&self, (width, height): (u32, u32)) -> String {
        let black = self.on_black();
        let colours = "setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709";
        match self.source.hdr {
            None => format!(
                "{black}scale={width}:{height}:flags=lanczos:out_color_matrix=bt709:out_range=tv,\
                 setsar=1,format=yuv420p,{colours}"
            ),
            // Smaller first: the float frames in between are large.
            Some(hdr) => format!(
                "{black}scale={width}:{height}:flags=lanczos,setsar=1,\
                 zscale=tin={}:pin=bt2020:min=bt2020nc:rin=tv:t=linear:npl=203,\
                 format=gbrpf32le,tonemap=tonemap=mobius:desat=0,\
                 zscale=tin=linear:p=bt709:t=bt709:m=bt709:r=tv,format=yuv420p,{colours}",
                hdr.name()
            ),
        }
    }

    /// The flash score, and the number of the output frame for the poster.
    async fn flash_check(&self, clip: Clip) -> Result<(f32, usize), Failure> {
        let (width, height) = fit(
            self.source.width,
            self.source.height,
            (flash::SIDE, flash::SIDE),
        );
        let filters = format!(
            "fps={},{}scale={width}:{height}:flags=area,setsar=1,format=yuv420p,{}",
            flash::FPS,
            self.on_black(),
            flash::filters()
        );
        self.ffmpeg(
            self.input(),
            &[
                "-map",
                &format!("0:{}", self.source.stream),
                "-an",
                "-sn",
                "-dn",
                "-t",
                &seconds(MAX_DURATION_MS),
                "-vf",
                &filters,
                "-f",
                "null",
                "-",
            ],
            1 << 20,
            None,
        )
        .await
        .map_err(|err| match err {
            // The first full decode: a file that fails here is broken, not hard to convert.
            Failure::File(_) => Failure::file(failure::UNREADABLE),
            other => other,
        })?;
        let read = async |name: &str| {
            let mut text = String::new();
            let mut file = open_plain(&self.folder.join(name)).await?;
            file.read_to_string(&mut text).await?;
            Ok::<_, std::io::Error>(text)
        };
        let badness = flash::values(&read(flash::FLASH_FILE).await?);
        let luma = flash::values(&read(flash::LUMA_FILE).await?);
        if luma.is_empty() {
            return Err(Failure::file(failure::UNREADABLE));
        }
        let at = flash::poster_frame(&luma) as f64 / f64::from(flash::FPS);
        Ok((
            flash::score(&badness),
            (at * clip.rate.per_second()).floor() as usize,
        ))
    }

    async fn video(
        &self,
        clip: Clip,
        tier: Tier,
        size: (u32, u32),
        progress: &watch::Sender<u64>,
    ) -> Result<(), Failure> {
        let filters = format!("fps={},{}", clip.rate, self.picture(size));
        let rate = tier.max_bits_per_second.to_string();
        let frames = u64::from(MAX_DURATION_MS / 1000 * MAX_FPS).to_string();
        let name = video_file(tier.height);
        self.ffmpeg(
            self.input(),
            &[
                "-map",
                &format!("0:{}", self.source.stream),
                "-an",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-t",
                &seconds(MAX_DURATION_MS),
                "-frames:v",
                &frames,
                "-vf",
                &filters,
                "-c:v",
                "libx264",
                "-profile:v",
                "high",
                "-preset",
                "medium",
                "-crf",
                CRF,
                "-maxrate",
                &rate,
                "-bufsize",
                &rate,
                "-pix_fmt",
                "yuv420p",
                "-threads",
                THREADS,
                "-fflags",
                "+bitexact",
                "-flags:v",
                "+bitexact",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
                &name,
            ],
            most_bytes(tier),
            Some(progress),
        )
        .await
    }

    /// `frame`: the clip's rate and which of its frames; `None` for a still.
    async fn poster(&self, frame: Option<(Clip, usize)>) -> Result<(), Failure> {
        let size = fit(self.source.width, self.source.height, POSTER_BOX);
        let pick = frame.map_or(String::new(), |(clip, n)| {
            format!("fps={},select=eq(n\\,{n}),", clip.rate)
        });
        // The WebP encoder turns RGB into the colours WebP means by itself.
        let filters = format!("{pick}{},format=bgra", self.picture(size));
        self.ffmpeg(
            self.input(),
            &[
                "-map",
                &format!("0:{}", self.source.stream),
                "-map_metadata",
                "-1",
                "-frames:v",
                "1",
                "-vf",
                &filters,
                "-c:v",
                "libwebp",
                "-quality",
                "82",
                "-f",
                "webp",
                POSTER,
            ],
            16 << 20,
            None,
        )
        .await
    }

    /// Six frames spread over the clip, from the smallest file made.
    async fn sheet(&self, from: &str, frames: u32) -> Result<(), Failure> {
        let (across, down) = SHEET;
        let cells = across * down;
        let pick = (0..cells)
            .map(|i| format!("eq(n\\,{})", frames * (2 * i + 1) / (2 * cells)))
            .collect::<Vec<_>>()
            .join("+");
        let filters = format!(
            "select={pick},scale={SHEET_WIDTH}:-2:flags=area,tile={across}x{down},format=bgra"
        );
        self.ffmpeg(
            own_file(from),
            &[
                "-map_metadata",
                "-1",
                "-fps_mode",
                "passthrough",
                "-frames:v",
                "1",
                "-vf",
                &filters,
                "-c:v",
                "libwebp",
                "-quality",
                "75",
                "-f",
                "webp",
                FRAMES,
            ],
            16 << 20,
            None,
        )
        .await
    }

    async fn measure(&self, name: &str) -> Result<Measured, Failure> {
        let mut args: Vec<String> = [
            "-hide_banner",
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_entries",
            "stream=nb_frames,duration",
        ]
        .map(str::to_owned)
        .to_vec();
        args.extend(own_file(name));
        let out = run::run(
            self.tools,
            &self.tools.ffprobe,
            self.folder,
            &args,
            self.budget(1 << 20),
            None,
        )
        .await?;
        let report: serde_json::Value = serde_json::from_slice(&out).unwrap_or_default();
        let field = |name: &str| {
            report["streams"][0][name]
                .as_str()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| *v > 0.0)
                .ok_or(Failure::file(failure::CONVERT_FAILED))
        };
        Ok(Measured {
            frames: field("nb_frames")? as u32,
            duration_ms: (field("duration")? * 1000.0).round() as u32,
        })
    }

    /// Checks a file ffmpeg made before it goes anywhere public: there, not empty, and what its
    /// name says.
    async fn made(&self, name: String, height: Option<u32>) -> Result<Made, Failure> {
        let bad = |_| Failure::file(failure::CONVERT_FAILED);
        let mut file = open_plain(&self.folder.join(&name)).await.map_err(bad)?;
        let bytes = file.metadata().await?.len();
        let mut head = [0; 12];
        file.read_exact(&mut head).await.map_err(bad)?;
        let right = match height {
            Some(_) => &head[4..8] == b"ftyp",
            None => head.starts_with(b"RIFF") && &head[8..] == b"WEBP",
        };
        if !right {
            return Err(Failure::file(failure::CONVERT_FAILED));
        }
        Ok(Made {
            name,
            height,
            bytes,
        })
    }
}

/// The most one video may weigh: its rate for the whole length, and a quarter over it.
pub fn most_bytes(tier: Tier) -> u64 {
    u64::from(tier.max_bits_per_second) / 8 * u64::from(MAX_DURATION_MS / 1000) * 5 / 4
}

fn own_file(name: &str) -> Vec<String> {
    ["-protocol_whitelist", "file", "-f", "mov", "-i", name]
        .map(str::to_owned)
        .to_vec()
}

fn seconds(ms: u32) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fit_their_box_with_even_sides_and_never_grow() {
        let hd = (1920, 1080);
        assert_eq!(fit(3840, 2160, hd), hd);
        assert_eq!(fit(1280, 720, hd), (1280, 720));
        assert_eq!(fit(1080, 1920, hd), (608, 1080));
        assert_eq!(fit(3840, 1600, hd), (1920, 800));
        // Odd sides lose a line rather than gain one.
        assert_eq!(fit(1281, 721, hd), (1280, 720));
        assert_eq!(fit(1283, 723, hd), (1282, 722));
        for (w, h) in [(1919, 1079), (2561, 1441), (3839, 2159), (1000, 3839)] {
            for tier in TIERS {
                let (a, b) = fit(w, h, (tier.width, tier.height));
                assert!(a % 2 == 0 && b % 2 == 0);
                assert!(a <= tier.width.min(w) && b <= tier.height.min(h), "{a}x{b}");
            }
        }
    }

    #[test]
    fn only_sizes_the_source_reaches_are_made() {
        let heights =
            |w: u32, h: u32| -> Vec<u32> { tiers(w, h).iter().map(|t| t.height).collect() };
        assert_eq!(heights(3840, 2160), [2160, 1080, 720]);
        assert_eq!(heights(3840, 1600), [2160, 1080, 720]);
        assert_eq!(heights(2160, 3840), [2160, 1080, 720]);
        assert_eq!(heights(2560, 1440), [1080, 720]);
        assert_eq!(heights(1920, 1080), [1080, 720]);
        assert_eq!(heights(1918, 1079), [720]);
        assert_eq!(heights(1280, 720), [720]);
    }
}
