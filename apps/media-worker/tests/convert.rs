//! Real conversions of generated clips: what comes out, and what is refused.

mod common;

use std::path::Path;

use common::{ask, close, frame, has_demuxer, make, tools, upload};
use cyex_tv_media_worker::INPUT;
use cyex_tv_media_worker::convert::{Screen, most_bytes};
use cyex_tv_shared::offline_screens::TIERS;

const X264: &str = "-c:v libx264 -preset ultrafast -pix_fmt yuv420p";

fn heights(screen: &Screen) -> Vec<u32> {
    screen.files.iter().filter_map(|f| f.height).collect()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_video_becomes_a_quiet_streamable_file_per_size() {
    let Some(tools) = tools() else { return };
    let (folder, screen) = upload(
        &tools,
        &format!(
            "-f lavfi -i testsrc2=s=1920x1080:r=60:d=2 -f lavfi -i sine=d=2 {X264} \
             -c:a aac -metadata title=secret -metadata location=+48.1+011.5/ a.mp4"
        ),
    )
    .await;
    let screen = screen.unwrap();
    assert!(screen.animated);
    assert_eq!((screen.width, screen.height), (1920, 1080));
    assert_eq!(screen.duration_ms, Some(2000));
    assert_eq!(heights(&screen), [1080, 720]);
    for (name, size) in [("1080.mp4", "1920x1080"), ("720.mp4", "1280x720")] {
        let path = folder.path().join(name);
        let about = ask(
            &tools,
            &path,
            "stream=codec_name,codec_type,profile,width,height,pix_fmt,r_frame_rate,nb_frames,\
             color_space,color_range:format_tags",
        );
        let (w, h) = size.split_once('x').unwrap();
        for line in [
            "codec_name=h264",
            "profile=High",
            "pix_fmt=yuv420p",
            "r_frame_rate=30/1",
            "nb_frames=60",
            "color_space=bt709",
            "color_range=tv",
            &format!("width={w}"),
            &format!("height={h}"),
        ] {
            assert!(about.lines().any(|l| l == line), "{name} {line}\n{about}");
        }
        assert!(!about.contains("audio"), "{about}");
        assert!(
            !about.contains("secret") && !about.contains("48.1"),
            "{about}"
        );
        // Fast start: the index is before the pictures.
        let bytes = std::fs::read(&path).unwrap();
        let at = |atom: &[u8]| bytes.windows(4).position(|w| w == atom).unwrap();
        assert!(at(b"moov") < at(b"mdat"));
    }
    let poster = ask(
        &tools,
        &folder.path().join("poster.webp"),
        "stream=width,height",
    );
    assert!(poster.contains("width=1920") && poster.contains("height=1080"));
    let sheet = ask(
        &tools,
        &folder.path().join("frames.webp"),
        "stream=width,height",
    );
    assert!(
        sheet.contains("width=960") && sheet.contains("height=360"),
        "{sheet}"
    );
}

#[tokio::test]
async fn a_4k_clip_gets_all_three_sizes_within_their_rates() {
    let Some(tools) = tools() else { return };
    // Noise is the worst case for the encoder: the rate limits must hold.
    let (_folder, screen) = upload(
        &tools,
        &format!(
            "-f lavfi -i testsrc2=s=3840x2160:r=30:d=1.5,noise=alls=40:allf=t {X264} -b:v 80M a.mp4"
        ),
    )
    .await;
    let screen = screen.unwrap();
    assert_eq!(heights(&screen), [2160, 1080, 720]);
    for (file, tier) in screen.files.iter().zip(TIERS) {
        let most = most_bytes(tier) / 10;
        // A tenth of the longest clip, and the encoder's one second of slack.
        let slack = u64::from(tier.max_bits_per_second) / 8;
        assert!(file.bytes <= most + slack, "{file:?} over {most}");
    }
}

#[tokio::test]
async fn sizes_that_are_odd_turned_or_stretched_come_out_right() {
    let Some(tools) = tools() else { return };
    // Odd sides.
    let (folder, screen) = upload(
        &tools,
        "-f lavfi -i testsrc2=s=1281x721:r=25:d=1 -c:v libx264 -preset ultrafast \
         -pix_fmt yuv444p a.mp4",
    )
    .await;
    assert_eq!(heights(&screen.unwrap()), [720]);
    let about = ask(
        &tools,
        &folder.path().join("720.mp4"),
        "stream=width,height,r_frame_rate",
    );
    assert!(
        about.contains("width=1280\nheight=720\nr_frame_rate=25/1"),
        "{about}"
    );

    // Recorded on its side: the red top must be on top again.
    let folder = common::folder();
    make(
        &tools,
        folder.path(),
        &format!(
            "-f lavfi -i color=blue:s=1920x1080:r=30:d=1,drawbox=w=300:h=1080:c=red:t=fill {X264} f.mp4"
        ),
    );
    make(
        &tools,
        folder.path(),
        "-display_rotation -90 -i f.mp4 -c copy t.mp4",
    );
    std::fs::rename(folder.path().join("t.mp4"), folder.path().join(INPUT)).unwrap();
    let screen = common::convert(&tools, folder.path()).await.unwrap();
    assert_eq!((screen.width, screen.height), (1080, 1920));
    assert_eq!(heights(&screen), [1080, 720]);
    let out = folder.path().join("1080.mp4");
    let about = ask(
        &tools,
        &out,
        "stream=width,height:stream_side_data=rotation",
    );
    assert!(about.contains("width=608\nheight=1080"), "{about}");
    assert!(!about.contains("rotation"), "{about}");
    let seen = frame(&tools, &out, 0.0, 2, 12);
    assert!(close(seen[0], [254, 0, 0], 12), "{seen:?}");
    assert!(close(seen[23], [0, 0, 254], 12), "{seen:?}");

    // Wide pixels.
    let (folder, screen) = upload(
        &tools,
        &format!("-f lavfi -i testsrc2=s=1440x1080:r=30:d=1,setsar=4/3 {X264} a.mp4"),
    )
    .await;
    let screen = screen.unwrap();
    assert_eq!((screen.width, screen.height), (1920, 1080));
    let about = ask(
        &tools,
        &folder.path().join("1080.mp4"),
        "stream=width,height,sample_aspect_ratio",
    );
    assert!(
        about.contains("width=1920\nheight=1080\nsample_aspect_ratio=1:1"),
        "{about}"
    );
}

#[tokio::test]
async fn gifs_keep_their_time_and_colours_and_lose_their_transparency() {
    let Some(tools) = tools() else { return };
    // 10 frames a second for 2 seconds, green on nothing.
    let (folder, screen) = upload(
        &tools,
        "-f lavfi -i color=black@0:s=1280x720:r=10:d=2,format=rgba,\
         drawbox=x=0:y=0:w=640:h=720:c=0x20c040@1:t=fill:replace=1,\
         split[a][b];[a]palettegen=reserve_transparent=1[p];[b][p]paletteuse a.gif",
    )
    .await;
    let screen = screen.unwrap();
    assert!(screen.animated);
    assert_eq!(screen.duration_ms, Some(2000));
    for file in ["720.mp4", "poster.webp"] {
        let seen = frame(&tools, &folder.path().join(file), 0.0, 4, 2);
        assert!(close(seen[0], [0x20, 0xc0, 0x40], 8), "{file} {seen:?}");
        assert!(close(seen[3], [0, 0, 0], 4), "{file} {seen:?}");
    }
}

#[tokio::test]
async fn strobes_are_marked_and_ordinary_clips_are_not() {
    let Some(tools) = tools() else { return };
    let grey = |level: &str| {
        format!("color=black:s=1280x720:r=30:d=2,geq=lum='{level}':cb=128:cr=128").replace('\'', "")
    };
    let quarter = "lt(X\\,W/2)*lt(Y\\,H/2)";
    for (name, source, flashing) in [
        ("strobe", grey("16+219*gte(mod(T*5\\,1)\\,0.5)"), true),
        (
            "a quarter, 4 a second",
            grey(&format!("16+219*{quarter}*gte(mod(T*4\\,1)\\,0.5)")),
            true,
        ),
        ("a fade", grey("125+100*sin(PI*T)"), false),
        (
            "two cuts a second",
            grey("16+219*mod(floor(T*2)\\,2)"),
            false,
        ),
        (
            "the test picture",
            "testsrc2=s=1280x720:r=30:d=2".to_owned(),
            false,
        ),
        (
            "noise",
            "color=gray:s=1280x720:r=30:d=2,noise=alls=60:allf=t".to_owned(),
            false,
        ),
    ] {
        let (_folder, screen) = upload(&tools, &format!("-f lavfi -i {source} {X264} a.mp4")).await;
        let screen = screen.unwrap();
        assert_eq!(
            screen.flashing(),
            flashing,
            "{name}: {:?}",
            screen.flash_score
        );
    }
}

/// A GIF of one-colour frames with these delays in hundredths of a second.
fn gif(delays: &[u16]) -> Vec<u8> {
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgba, RgbaImage};
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        for (i, delay) in delays.iter().enumerate() {
            let shade = (i % 2) as u8 * 40 + 60;
            let picture = RgbaImage::from_pixel(1280, 720, Rgba([shade, shade, shade, 255]));
            let delay = Delay::from_numer_denom_ms(u32::from(*delay) * 10, 1);
            encoder
                .encode_frame(Frame::from_parts(picture, 0, 0, delay))
                .unwrap();
        }
    }
    out
}

#[tokio::test]
async fn gif_delays_are_played_as_browsers_do() {
    let Some(tools) = tools() else { return };
    let run = async |delays: &[u16]| {
        let folder = common::folder();
        std::fs::write(folder.path().join(INPUT), gif(delays)).unwrap();
        let screen = common::convert(&tools, folder.path()).await;
        (folder, screen)
    };
    // No delay means a tenth of a second.
    let (_folder, screen) = run(&[0; 12]).await;
    assert_eq!(screen.unwrap().duration_ms, Some(1200));
    // Uneven delays, the last one long: the length is the sum.
    let (folder, screen) = run(&[10, 50, 7, 100]).await;
    let length = screen.unwrap().duration_ms.unwrap();
    assert!(length.abs_diff(1670) <= 34, "{length}");
    // The third frame shows from 0.60 to 0.67 seconds only.
    let grey = |at| frame(&tools, &folder.path().join("720.mp4"), at, 2, 2)[0];
    assert!(close(grey(0.3), [100; 3], 8), "{:?}", grey(0.3));
    assert!(close(grey(0.61), [60; 3], 8), "{:?}", grey(0.61));
    assert!(close(grey(1.0), [100; 3], 8), "{:?}", grey(1.0));
    // One frame is a still, however long it says it lasts.
    let (folder, screen) = run(&[500]).await;
    let screen = screen.unwrap();
    assert!(!screen.animated);
    assert_eq!(screen.duration_ms, None);
    assert_eq!(names(folder.path()), [INPUT, "poster.webp"]);
    let (_folder, screen) = run(&[5, 5]).await;
    assert_eq!(screen.unwrap_err(), "too_short");
}

#[tokio::test]
async fn webm_and_moving_pictures_are_taken() {
    let Some(tools) = tools() else { return };
    let source = "-f lavfi -i testsrc2=s=1280x720:r=20:d=1.5";
    let mut clips = vec![
        format!("{source} -c:v libvpx -b:v 2M -deadline realtime -cpu-used 8 a.webm"),
        format!("{source} -c:v libvpx-vp9 -b:v 2M -deadline realtime -cpu-used 8 b.webm"),
        format!("{source} -c:v apng -f apng c.png"),
        format!("{source} {X264} -f mov d.mov"),
    ];
    if has_demuxer(&tools, "webp_anim") {
        clips.push(format!("{source} -c:v libwebp_anim -quality 60 e.webp"));
    } else {
        eprintln!("this ffmpeg can't read animated WebP; skipping that one");
    }
    for clip in clips {
        let (_folder, screen) = upload(&tools, &clip).await;
        let screen = screen.unwrap();
        assert!(screen.animated, "{clip}");
        let length = screen.duration_ms.unwrap();
        assert!(length.abs_diff(1500) <= 50, "{clip} {length}");
        assert_eq!(heights(&screen), [720], "{clip}");
    }
}

#[tokio::test]
async fn transparent_moving_pictures_lie_on_black() {
    let Some(tools) = tools() else { return };
    // A red half on white that is fully transparent: white must not shine through.
    let source = "-f lavfi -i color=white@0:s=1280x720:r=10:d=1,format=rgba,\
                  drawbox=x=0:y=0:w=640:h=720:c=red@1:t=fill:replace=1,\
                  drawbox=x=400:y=0:w=80:h=80:c=blue@1:t=fill:replace=1:enable=gte(t\\,0.5)";
    let mut clips = vec![
        format!("{source} -c:v apng -f apng a.png"),
        format!("{source} -c:v libvpx-vp9 -pix_fmt yuva420p -deadline realtime -cpu-used 8 b.webm"),
        format!("{source} -frames:v 1 c.png"),
        format!("{source} -frames:v 1 -c:v libwebp -lossless 1 d.webp"),
    ];
    if has_demuxer(&tools, "webp_anim") {
        clips.push(format!("{source} -c:v libwebp_anim -lossless 1 e.webp"));
    }
    for clip in clips {
        let (folder, screen) = upload(&tools, &clip).await;
        let still = !screen.unwrap().animated;
        assert_eq!(still, clip.contains("-frames:v"), "{clip}");
        let file = if still { "poster.webp" } else { "720.mp4" };
        let seen = frame(&tools, &folder.path().join(file), 0.0, 4, 2);
        assert!(close(seen[0], [254, 0, 0], 12), "{clip} {seen:?}");
        assert!(close(seen[3], [0, 0, 0], 6), "{clip} {seen:?}");
    }
}

#[tokio::test]
async fn hdr_and_ten_bit_become_ordinary_colours() {
    let Some(tools) = tools() else { return };
    // Mid grey (reference white at 75 % HLG signal) in both HDR curves.
    for (transfer, args) in [
        ("arib-std-b67", "-c:v libx265 -preset ultrafast"),
        ("smpte2084", "-c:v libx265 -preset ultrafast"),
    ] {
        let clip = format!(
            "-f lavfi -i testsrc2=s=1280x720:r=30:d=1 -vf \
             zscale=tin=bt709:pin=bt709:min=bt709:rin=tv:t={transfer}:p=bt2020:m=bt2020nc:r=tv:npl=203,format=yuv420p10le {args} \
             -x265-params log-level=error -color_trc {transfer} -color_primaries bt2020 \
             -colorspace bt2020nc -tag:v hvc1 a.mp4"
        );
        let (folder, screen) = upload(&tools, &clip).await;
        screen.unwrap();
        let out = folder.path().join("720.mp4");
        let about = ask(&tools, &out, "stream=pix_fmt,color_transfer");
        assert!(
            about.contains("pix_fmt=yuv420p\ncolor_transfer=bt709"),
            "{about}"
        );
        // Not the washed-out grey that untouched HDR shows: the pure colours stay strong.
        let seen = frame(&tools, &out, 0.0, 64, 36);
        let most = seen
            .iter()
            .map(|c| c.iter().max().unwrap() - c.iter().min().unwrap())
            .max();
        assert!(most > Some(150), "{transfer} {most:?}");
    }
    let (folder, screen) = upload(
        &tools,
        "-f lavfi -i testsrc2=s=1280x720:r=30:d=1 -c:v libx264 -preset ultrafast \
         -pix_fmt yuv420p10le a.mp4",
    )
    .await;
    screen.unwrap();
    let about = ask(&tools, &folder.path().join("720.mp4"), "stream=pix_fmt");
    assert!(about.contains("pix_fmt=yuv420p\n"), "{about}");
}

#[tokio::test]
async fn stills_get_a_poster_only() {
    let Some(tools) = tools() else { return };
    for name in ["a.png", "b.jpg", "c.webp"] {
        let (folder, screen) = upload(
            &tools,
            &format!("-f lavfi -i testsrc2=s=2560x1440 -frames:v 1 {name}"),
        )
        .await;
        let screen = screen.unwrap();
        assert!(!screen.animated && !screen.flashing());
        assert_eq!((screen.width, screen.height), (2560, 1440));
        assert_eq!(screen.files.len(), 1);
        assert_eq!(names(folder.path()), [INPUT, "poster.webp"]);
        let about = ask(
            &tools,
            &folder.path().join("poster.webp"),
            "stream=width,height",
        );
        assert!(about.contains("width=1920\nheight=1080"), "{name} {about}");
    }
}

#[tokio::test]
async fn files_outside_the_limits_are_refused_with_their_code() {
    let Some(tools) = tools() else { return };
    let clip = |size: &str, rate: u32, seconds: f32| {
        format!("-f lavfi -i color=gray:s={size}:r={rate}:d={seconds} {X264} a.mp4")
    };
    for (args, code) in [
        (clip("1280x720", 10, 16.0), "too_long"),
        (clip("1280x720", 30, 0.5), "too_short"),
        (clip("640x360", 30, 2.0), "too_small"),
        (clip("4096x2304", 10, 1.0), "too_big"),
        (
            "-f lavfi -i testsrc2=s=640x360 -frames:v 1 a.png".to_owned(),
            "too_small",
        ),
        (
            "-f lavfi -i color=red:s=6000x6000 -frames:v 1 a.png".to_owned(),
            "too_big",
        ),
        // Sound alone, a playlist, another container, another codec.
        (
            "-f lavfi -i sine=d=2 -c:a aac a.mp4".to_owned(),
            "unreadable",
        ),
        (
            format!("-f lavfi -i color=gray:s=1280x720:d=2 {X264} -f hls a.m3u8"),
            "unsupported_format",
        ),
        (
            format!("-f lavfi -i color=gray:s=1280x720:d=2 {X264} a.mkv"),
            "unsupported_format",
        ),
        (
            "-f lavfi -i color=gray:s=1280x720:d=2 -c:v mpeg4 a.mp4".to_owned(),
            "unsupported_format",
        ),
    ] {
        let (_folder, screen) = upload(&tools, &args).await;
        assert_eq!(screen.unwrap_err(), code, "{args}");
    }
    // Up to half a second over passes and is cut.
    let (_folder, screen) = upload(&tools, &clip("1280x720", 10, 15.4)).await;
    assert_eq!(screen.unwrap().duration_ms, Some(15_000));
}

#[tokio::test]
async fn broken_and_lying_files_end_without_a_screen() {
    let Some(tools) = tools() else { return };
    let folder = common::folder();
    make(
        &tools,
        folder.path(),
        &format!("-f lavfi -i testsrc2=s=1280x720:r=30:d=2 {X264} -movflags +faststart a.mp4"),
    );
    let good = std::fs::read(folder.path().join("a.mp4")).unwrap();
    let run = async |bytes: &[u8]| {
        let folder = common::folder();
        std::fs::write(folder.path().join(INPUT), bytes).unwrap();
        common::convert(&tools, folder.path()).await
    };
    // Cut off in the middle, the start alone, and noise behind a real header.
    assert_eq!(run(&good[..200]).await.unwrap_err(), "unreadable");
    let mut noise = good[..good.len() / 2].to_vec();
    noise.truncate(64);
    noise.extend((0..200_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    assert_eq!(run(&noise).await.unwrap_err(), "unreadable");
    // The header says 2 seconds; the pictures stop long before.
    let mut empty = good.clone();
    let data = good.windows(4).position(|w| w == b"mdat").unwrap() + 4;
    empty.truncate(data + (good.len() - data) / 5);
    let cut = run(&empty).await;
    assert!(cut.is_err(), "{cut:?}");
}
