# 0012: Image encoding for emote files

- Status: accepted (pending the owner's review); amended 2026/11/26 (animated AVIF)
- Date: 2026/11/16
- Reading AVIF uploads: ADR 0095 (2026/12/25). This one covers the files the worker makes.

## Context
PLAN.md Phase 3 asks for WebP and AVIF at 1x to 4x, a static first frame for animated emotes, and a benchmark of `image` + `ravif` against libavif and libwebp bindings before choosing. The worker must stay small, build on Linux and Windows, and pass `cargo deny` (ADR 0007). The workspace forbids `unsafe` in our own code, so encoders are used through safe wrappers.

## What was measured
A release build on the development machine (Windows, one thread per encode), encoding a deliberately noisy RGBA test image (worst case; real emotes compress far better):

| Encoder | Setting | 32 px | 128 px | 30 frames, 128 px |
|---|---|---|---|---|
| libwebp via `webp-animation` | lossy, quality 90, method 4 | 0.6 ms, 656 B | 2.1 ms, 6.5 KB | 59 ms, 194 KB |
| `ravif` (rav1e, pure Rust) | quality 80, speed 6 | 4.6 ms, 888 B | 36.7 ms, 5.8 KB | — |
| `ravif` | quality 80, speed 8 | 2.9 ms, 891 B | 34.0 ms, 5.8 KB | — |
| `ravif` | quality 80, speed 10 | 1.1 ms, 1.1 KB | 8.8 ms, 8.2 KB | — |

libavif was not measured: its bindings build libavif and an AV1 encoder (aom or rav1e) with CMake, which neither the development machine nor CI has set up. Its only gain here would be animated AVIF.

## Decision
- **WebP: libwebp**, through `webp-animation` (MIT/Apache-2.0; libwebp itself is BSD-3-Clause, compiled from source by `libwebp-sys2` with `cc`). Lossy, quality 90, method 4. The same encoder writes still images: a one-frame "animation" comes out as a plain still WebP (no `ANIM` chunk; checked). `image`'s own WebP encoder only writes lossless stills, so it can't do animated emotes.
- **AVIF: `ravif`** (BSD-3-Clause, pure Rust), quality 80, speed 8: nearly speed 6's size at a fraction of the time. Used for still emotes and for the static first frame of animated ones.
- **No animated AVIF in v1** (replaced 2026/11/26, see the amendment below). `ravif` writes still images only. Animated emotes get animated WebP plus static WebP and AVIF first frames. Revisit with libavif when the worker image (Phase 9) can build it.
- Sizes: 1x is 32 px tall, then 64, 96 and 128 px; width keeps the aspect ratio, capped at four times the height (wider emotes are scaled to fit). Nothing is scaled up: a small original gives its own size at the larger scales. Resizing is Lanczos3 from `image`.
- Files per emote (ADR 0003's names): `1x.webp` … `4x.webp`, `1x.avif` … `4x.avif` for still emotes; for animated ones `1x.webp` … `4x.webp` (animated), `1x_static.webp` … `4x_static.webp` and `1x_static.avif` … `4x_static.avif`.
- The worker writes the WebP files first and records them, so the emote is usable, then the AVIF files.

## Consequences
- The worker needs a C compiler at build time (for libwebp), which the Rust images already have.
- Clients that want animated AVIF don't get it yet; every client that shows WebP is covered.
- The pipeline lives in `crates/media`, with nothing emote-specific in it, so cosmetic badge art can use it later.

## Amendment (owner, 2026/11/22): at most 128 px tall
Owner: "emotes should be max 128px tall". They already were: 4x (128 px) is the largest emote size, and no emote size goes past it (`Profile::EMOTE` has no sizes past 4x). It is now pinned: `cyex_tv_media::encode::EMOTE_MAX_HEIGHT` (128) with a compile-time check against `BASE_HEIGHT × 4`, and tests that every size of any original (up to 1000 × 1000, tall, wide, odd sizes) is at most 128 px tall and at most 512 px wide. The emote page shows all four sizes at once, the 4x one in focus.

## Amendment (owner approved, 2026/11/26): animated AVIF
The worker now also makes animated AVIF for animated emotes, badges and paints, next to the animated WebP, and lists one only where it is no larger than that WebP **and** at least as close to the source.

**Encoder.** `rav1e` 0.8 (BSD-2-Clause, pure Rust), the AV1 encoder `ravif` already brought in, driven directly as a video: no new crate, no C library, nothing new for `cargo deny`. libavif and SVT-AV1 were left out: their bindings build C code with CMake, which the build image and CI don't have; the worker image has no ffmpeg (checked: `Dockerfile` installs only `libwebp*`, `curl` and CA certificates). The container is written in `crates/media/src/avis.rs`: an AV1 image sequence (`ftyp` `avis`), a colour track (4:2:0, BT.601, full range) and, when any pixel isn't opaque, an alpha track (monochrome, `auxl`/`auxv`, the alpha URN), an edit list that repeats with an indefinite duration (readers loop it forever), and a primary item that is the first frame (pointing at the first sample's bytes) for readers that show only still AVIF. Checked in Chromium: every test file decodes with all its frames, loops forever (`repetitionCount` Infinity) and keeps its transparency.

**What was measured** (release build, one thread, the test pictures of `avis::tests::measure_animated_avif`: a flat cartoon disc with an outline over transparency, a smooth gradient, and per-pixel noise as the worst case; luma PSNR against the source over the pixels that aren't fully transparent; WebP is the pipeline's lossy quality 90, method 4):

| Picture | Size × frames | WebP | AVIF q96, speed 9 | AVIF ÷ WebP |
|---|---|---|---|---|
| cartoon | 32² × 30 | 14.8 KB, 13 ms, 41.4 dB | 13.7 KB, 118 ms, 41.9 dB | 93 % |
| cartoon | 128² × 30 | 51.3 KB, 26 ms, 44.1 dB | 40.2 KB, 0.9 s, 47.2 dB | 78 % |
| cartoon | 128² × 120 | 221 KB, 104 ms, 44.1 dB | 150 KB, 3.6 s, 46.7 dB | 68 % |
| cartoon | 512×128 × 60 | 112 KB, 71 ms, 44.0 dB | 79 KB, 4.7 s, 47.2 dB | 71 % |
| cartoon | 512² × 60 | 401 KB, 0.4 s, 46.7 dB | 222 KB, 18.6 s, 53.9 dB | 55 % |
| gradient | 128² × 120 | 72 KB, 0.1 s, 47.4 dB | 21 KB, 3.7 s, 57.3 dB | 28 % |
| gradient | 512² × 60 | 200 KB, 0.7 s, 51.2 dB | 60 KB, 28.9 s, 56.9 dB | 30 % |
| noise | 128² × 120 | 838 KB, 0.2 s, 41.3 dB | 827 KB, 7.1 s, 43.2 dB | 99 % |
| noise | 512×128 × 60 | 1.62 MB, 0.4 s, 41.4 dB | 1.65 MB, 14.7 s, 43.3 dB | 102 % |
| noise | 512² × 60 | 6.43 MB, 1.7 s, 41.4 dB | 6.58 MB, 58.5 s, 43.2 dB | 102 % |

Settings tried and dropped: quality 80 (the still files' setting) is much smaller but far worse (cartoon 29 dB against WebP's 44); quality 90 to 98 at speed 10 needs about 1.5 to 2 times WebP's bytes to match its quality on flat art; speed 8 is 20 to 30 % smaller than 9 but 1.3 to 1.8 times slower. Quality 96 at speed 9 was at least as close to the source as WebP on every picture, smaller on flat art and smooth pictures, about even on noise. AVIF costs 10 to 40 times WebP's encode time, which is why the work is capped.

**Decision.**
- Every animated size except `original` (kept lossless WebP, its pixels are the upload's) gets an animated AVIF, named like the WebP: `1x.avif` … `4x.avif` for emotes, `1x.avif`, `128.avif` … for badges, `is_static` false, `mime` `image/avif`. The still `_static.avif` files stay as they were.
- **Listed only when it beats the WebP**: no more bytes than the animated WebP at that size, and a luma PSNR at least that WebP's (the AVIF's from rav1e's own reconstruction, the WebP's by decoding it; both against the same source frames). Otherwise it isn't stored or listed and clients use the WebP. So a size can have WebP only; clients read the file list.
- **Work and time caps**, so a job stays inside its time limit (120 s, #175): at most 8 M pixel-frames of animated AVIF per picture (width × height × frames summed over the sizes; past it the largest size stops first, so the chat sizes keep theirs: a 4:1 emote keeps every size up to 65 frames, a square one up to 260), On the measuring machine that is about 10 s for flat art and 30 s for noise at the cap, on one core. The files never depend on the machine, its cores or its load (2026/12/07): the work cap counts pixels, not time, and the tiles a large animated AVIF is cut into follow its size only (the cores decide just how many threads encode them). The one time check left is a backstop for a stalled machine: once a pass has run 90 s (wall time), no animated AVIF is kept, so the job still ends inside its limit. No upload within the limits gets near it on a working machine.
- One rav1e thread per stream (the worker runs jobs side by side). The tests build `rav1e` optimised (`[profile.dev.package.rav1e]`), as unoptimised it is too slow for them.

**Consequences.** Animated pictures take longer to make (seconds, bounded as above). Storage grows by at most one file per animated size, only where it saves bytes. Clients that prefer AVIF (`mime`) pick the animated one where it is listed; the website and the extension keep using WebP for now.

## Amendment (owner, 2026/12/03): the website serves AVIF for stills only
Owner: "AVIF: stills only". Changed for paints on 2026/12/25: ADR 0096.

- **Worker.** A still AVIF (a still picture's `1x.avif` …, an animated one's `1x_static.avif` …, badge and paint sizes alike) is now stored and listed only when it is **smaller** than the still WebP of the same size; otherwise that size has WebP only. Before, every still size got one, whatever its size. Same `ravif` settings (quality 80, speed 8), so the encode cost is unchanged. Measured on the site's own pictures: a rendered 3D logo keeps AVIF at every size (1x 1.07 KB against 1.59 KB WebP, 4x 3.8 KB against 9.4 KB); a flat icon and smooth gradients keep none (WebP is smaller there). Animated AVIF is unchanged.
- **Website.** No `<picture>` and no new `srcset` (both kept removed pages in memory in Chromium). The browser's AVIF support is checked once and remembered; when an image's address is first built, a still picture whose WebP has an AVIF twin in `files` gets the AVIF address. Server-rendered images stay WebP, an image never changes file once it loads, an AVIF that fails falls back to its WebP once, and animated emotes playing always get WebP.
- **API and extension.** No change: `files` already listed the AVIF entries; now some sizes simply have none. Clients look for `.webp` by name and are unaffected.
- **Existing pictures** keep the AVIF files they have until they are made again (a still AVIF larger than its WebP is still listed for them); the website offers it where listed.
- **Backfill.** Staff with `roles.manage` can run `startAvifBackfill` (GraphQL): the worker job `emotes.avif_backfill` goes through every emote file, then every badge and paint picture, 200 at a time, newest first, and removes each still AVIF whose recorded size is not smaller than the WebP with the same stem: first its list entry (committed), then its object and CDN URL. A delete or purge that fails afterwards does not fail the batch; the audit entry counts such objects as `orphaned`. It uses the recorded sizes only (no encoding, no downloads), never touches WebP files or animated AVIF, writes one audit entry per batch with counts, and a second run changes nothing. One run at a time (`avif_backfill_running`).

## Amendment (2026/12/03): animated WebP is decoded by libwebp
Animated WebP uploads made of sub-rectangle frames with "dispose to background" (the usual shape from other emote sites) came out with every earlier frame still showing. `image`'s WebP decoder (`image-webp` 0.2.4) clears a disposed frame's rectangle only to a background colour the caller sets (none by default), and clears an opaque frame's rectangle with a 3-byte stride on its 4-byte canvas. Animated WebP is now decoded with libwebp's own animation decoder, through `webp-animation` (already used to encode; nothing new for `cargo deny`), single-threaded, clearing to transparent and ignoring the file's background colour, as browsers do. The frame count is read from the chunk headers first, so too many frames stop before any decoding; a frame that doesn't decode is an error. Canvases past libwebp's 3840 × 2160 cap (only very large paints) keep `image`'s decoder, told to clear to transparent. GIF and APNG were checked with every disposal and blend mode and were already right. Emotes made before the fix keep their files until they are transcoded again.

## Amendment (owner approved, 2026/12/23): a 256 px size, no rim, lossless flat art
Emotes looked soft where they are shown large: the biggest file was 128 px, and downscaling left a faint light rim beside hard outlines.

- **`8x` (256 px).** Made only when the original is at least 256 px tall (owner: only if the original is that size), so nothing is scaled up and a smaller original has no such file. Same names as the other sizes (`8x.webp`, `8x_static.webp`, AVIF by the same rules), `scale` 8. An animated one over 2 MB keeps only its still frame. The emote page shows it, and pictures drawn wider than 4x covers use it. Chat sizes stay 1x to 4x, at most 128 px; clients that read those alone are unaffected.
- **No rim.** Lanczos3 overshoots beside a hard edge. Each value is now held between the lowest and highest of the source pixels within one resized pixel. Every emote size (`Profile::crisp`), chat ones too: same pixel sizes, timing and names. Badges, paints and profile pictures are made as before.
- **Lossless stills.** A still emote file is saved as lossless WebP where that is no larger than the lossy one, and then has no AVIF (which would only blur it).
- **Existing emotes.** Originals are kept, so the worker makes emotes with an original at least 256 px tall and no `8x` again (`apps/worker/src/remake.rs`): by itself after a deploy, three at a time, only while no emote is waiting. The CDN copies of their old files are purged; a browser that already has one keeps it until it expires. Smaller originals keep the files they have.
