# 0095. AVIF uploads

- Status: accepted
- Date: 2026/12/25
- Extends ADR 0012 (image encoding) and ADR 0007 (licence)

## Context

Paints, badges, emotes and profile pictures are taken as PNG, APNG, GIF, WebP or JPEG. AVIF was refused because reading it needed dav1d, a C library. So the website converted an AVIF in the browser first, which makes a small file several times larger (WebP or GIF), can push it over the upload limit and loses quality. People should upload still and animated AVIF as they are.

Uploads come from strangers, so the decoder must not be able to corrupt memory, and the workspace forbids `unsafe` in our own code.

## Decision

- **Container: `zenavif-parse`** 0.7 (MPL-2.0).
- **AV1: `rav1d-safe`** 0.8 (AGPL-3.0-only or commercial; we take the AGPL), a port of rav1d with its SIMD written in safe Rust. Only `bitdepth_8`, `bitdepth_16` and, since 0.8.3, `forbid-unsafe`, which refuses unsafe code in it whatever else is turned on. Never `asm`, `c-ffi`, `partial_asm` or `untracked`: `deny.toml` refuses them. In this build both crates forbid `unsafe` in their own code. Some crates under them do contain it (`archmage`, `safe_unaligned_simd`, `rav1d-disjoint-mut`, `zerocopy`).
- **Where**: `crates/media` reads AVIF into the same RGBA frames as every other format (`avif_in` for the container, the limits and the frames, `yuv` for the colours). The checks, hashes and encoders after that are the ones every upload goes through, and the files made are the same as before.
- **Limits don't change.** Sides, frames, duration and total pixels are read from the container and checked before any AV1 is decoded. The decoder is told the size the container states and can't make a larger picture, and a few bytes can't ask it for many hidden pictures. Its memory is capped too (112 MB of pictures for the colours, 50 MB for the transparency), so a few very large files inside the limits are refused with their own message: with the paint limits, most animated 4096×4096. Animated 4096×512 and 2048×2048 and a 4096×4096 still are read. The largest files made to use much memory took a check to 293 MB, of the 512 MB the API has.
- **One core per file**, on a thread of its own with a large stack. A panic in the decoder ends that thread and becomes an error on that upload.
- **Colours** as Chromium shows them. Wide gamut and HDR pictures are converted to sRGB, and 10 and 12 bit become 8.
- **What can't be read is refused with a reason** (overlays, some ways of storing transparency), never shown wrongly on purpose.

## Alternatives

- **dav1d** (C library). The fastest, but it needs meson, nasm and a C interface in the build and the images, and a memory bug in it would be a memory bug in the API and the worker. Running it as a separate program (as the media worker does with ffmpeg, ADR 0093) would contain that, at the cost of a process and a second pipeline for one format.
- **rav1d** (the Rust port of dav1d). It keeps dav1d's C-style interface, so calling it needs `unsafe` in our code, and it is built around the same assembly.
- **Converting in the browser** (what the website did). No server work, but larger files, a second lossy step, and only the website gets it: API clients and other apps still can't send AVIF.

## Consequences

- **Licence.** The platform is AGPL-3.0-only, so using `rav1d-safe` under the AGPL fits. `deny.toml` allows AGPL-3.0-only for that one crate, not in general. A closed or differently licensed use of `crates/media` would need the commercial licence or another decoder. `zenavif-parse` is MPL-2.0, already allowed.
- **Dependencies.** New crates are MIT, Apache-2.0, BSD-2-Clause, Zlib or CC0 apart from the two above. No known advisory against any of them (2026/12/25). `rav1d-safe` is young and has one publisher; a fix may have to wait for them. On 2027/01/01 they withdrew every version up to 0.8.2. We moved to 0.8.3 the same day, after it gave the same results as 0.7.1 on 40.000 damaged small files and 600 larger animations.
- **Build.** No new tool or system library. Since 0.8.3 `nasm-rs` and `cc` are no longer built for `rav1d-safe` (they come only with its assembly features), so the Dockerfile is unchanged. Release binaries grow by about 4.5 MB (measured on Windows: API 52.5 to 57.0 MB, worker 16.8 to 21.1 MB). `rav1d-safe` takes about a minute to compile and the other new crates under a minute together, partly side by side.
- **The website** sends AVIF as it is. ADR 0012's rules for the AVIF files we make are unchanged.

## Measured

A release build on the development machine (Windows, 16 threads, other work running, so read the times as rough), generated pictures: moving gradients with soft transparency and grain. AVIF is 8 bit 4:2:0; WebP is lossy quality 90 of the same frames. "Upload check" is what the API does before it answers (full decode and the chat size check); "worker" is the full set of files.

Light grain (the AVIF files are far smaller than the WebP):

| Picture | AVIF / WebP size | Decode | Upload check | Worker |
|---|---|---|---|---|
| 512² × 120 | 58 KB / 3.1 MB | 0.24 s / 0.30 s | 2.8 s / 2.0 s | 10 s / 13 s |
| 4096×512 still | 20 KB / 152 KB | 0.09 s / 0.06 s | 0.4 s / 0.3 s | 2.0 s / 3.1 s |
| 4096×512 × 24 | 67 KB / 4.9 MB | 0.72 s / 0.63 s | 4.5 s / 4.9 s | 12 s / 15 s |
| 512² × 500 (131 MP) | 235 KB / 13 MB | 1.4 s / 2.0 s | 11 s / 12 s | 33 s / 30 s |
| 4096×512 × 62 (130 MP) | 137 KB / 13 MB | 1.7 s / 1.3 s | 9.5 s / 8.0 s | 21 s / 27 s |

Heavy grain at the paint pixel limit (the AVIF files are about 11 MB, over the 8 MB a paint may be). Not measured: 10 bit, 4:4:4, film grain, or a file made to be slow.

| Picture | Decode | Upload check | Worker |
|---|---|---|---|
| 512² × 500, AVIF / WebP | 3.2 s / 2.7 s | 12 s / 11 s | 42 s / 31 s |
| 4096×512 × 62, AVIF / WebP | 3.0 s / 3.6 s | 13 s / 16 s | 36 s / 44 s |

Reading AVIF costs about what reading WebP does; the time goes into making the files.

- **Worker (120 s per job):** the hardest paint takes 42 s here, so a server core up to about 2.5 times slower still fits.
- **API (5 minutes for upload routes):** the hardest paint is checked in about 13 s. The proxy in front may give up sooner than the API does.
- **One CPU in production.** The API checks one upload at a time there, and one that waits more than 10 s gets `503 busy`. A busy AVIF near 8 MB can use that up by itself; with WebP or GIF it takes two or three large uploads in a row.
- **Emotes** may be up to 1000 MP, about 7.5 times a paint. The upload check of one that large, pinned to one core: GIF 4.3 s, WebP 4.9 s, AVIF 6.2 s, AVIF with transparency 8.3 s, a busy 8 MB AVIF 11.4 s. The worker's time for an emote that large was not measured, in any format.
