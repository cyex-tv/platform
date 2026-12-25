# 0096. Animated AVIF for the larger paint sizes

- Status: accepted (owner approved 2026/12/25)
- Date: 2026/12/25
- Extends ADR 0012 (image encoding); changes its amendment of 2026/12/03 for paints

## Context

An animated paint uploaded as a 2.2 MB AVIF (1024×256, 250 frames) becomes many times larger as WebP: its first 24 frames alone are 0.8 MB at 2x and 2.3 MB at 4x. ADR 0012 already makes animated AVIF, but only up to 8 million pixels per picture, so a job stays inside its two minutes. A paint like this gets it at 1x at most. And the website drew animated pictures as WebP only.

## Decision

- **A job of its own**, `cosmetic.paint_avif`, makes `2x.avif` and `4x.avif` (`is_static` false) for animated paints. It is queued when the paint's other files are ready, so a new paint is usable as soon as before.
- **A lane of its own** in the worker runs it, one paint at a time on one core. Uploads and deletions never wait behind it. An attempt may take 45 minutes. On a shutdown the job goes back in the queue at once with its attempt given back.
- **Only where it helps.** A size is made when its WebP is at least 100 KB and it has no animated AVIF yet, and kept only when it is smaller. Files over 1024×256 and uploads over 2 million pixels a frame are left out, because of memory: the worker has 1 GB, and an upload may be in the works at the same time. So a paint wider than 4:1 gets its 2x only.
- **Quality 90, speed 9**, not the 96 of the other animated AVIFs. The rule that an AVIF must be as close to the source as its WebP does not apply to these files: they are 1 to 3 dB further away and half the size of quality 96.
- **Existing paints** get the files by themselves after a deploy, newest first, one at a time.
- **The website** draws paints with the AVIF twin of the size it picked, where it is listed and the browser shows AVIF. The owner's "AVIF: stills only" still holds for emotes, badges and profile pictures. An image never changes file once it loads.

## Measured

The paint above, its first 24 frames, one thread, release build on the development machine with other work running. PSNR is luma against the source.

| Size | WebP | AVIF q96 | AVIF q90 | AVIF q80 |
|---|---|---|---|---|
| 2x (512×128) | 769 KB, 42.5 dB | 229 KB, 44.9 dB | 112 KB, 39.9 dB | 47 KB, 35.5 dB |
| 4x (1024×256) | 2263 KB, 43.8 dB | 515 KB, 46.6 dB | 261 KB, 42.7 dB | 126 KB, 38.4 dB |

The whole paint (all 250 frames): `2x.avif` 1.0 MB and `4x.avif` 2.5 MB after 206 seconds. Next to the original they look the same, on a name and at full size.

Memory of the whole job: about 270 MB for this paint. A 4096×512 one with 2048×256 as its 4x took 582 MB, hence the limit.

## Consequences

- API: no new fields. A paint's `files` can gain two `avif` entries some minutes after it is ready. Clients that look for WebP are unaffected.
- One of the worker's two cores is busy while a paint is made, and for a while after the first deploy.
- Browsers that show still but not animated AVIF (Firefox before 113, Safari before 16.4) may show a paint standing still.
- The animated AVIF encoder now also takes sizes that are no multiple of 8, which failed before and left the WebP alone.
