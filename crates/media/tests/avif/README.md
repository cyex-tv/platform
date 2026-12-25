# AVIF test files

Our own drawings (gradients, a disc, a square, a "T"), made by `python make.py` with encoders
other than the ones in this crate: libaom through ffmpeg 9.0, libheif and libaom through sharp 0.35.
Each `name.avif` has a `name.png` with another decoder's picture of it (an animation's frames top to
bottom). The frame delays are written out in `../avif_uploads.rs`.

| Files | Made with | Reference from |
| --- | --- | --- |
| `still-*` (limited and full range; 4:2:0, 4:2:2, 4:4:4; 8, 10 and 12 bit; BT.601 where named) | ffmpeg `libaom-av1` | 4:4:4: sharp (libheif); others: ffmpeg |
| `odd-33x65-420`, `square-72` | ffmpeg `libaom-av1` | ffmpeg |
| `odd-1x1` (4:4:4) | ffmpeg `libaom-av1` | sharp |
| `grey` (full range) | ffmpeg, `gray` | sharp |
| `grey-10bit-limited` | ffmpeg, `gray10le`, values scaled to limited range by `make.py` | dav1d's values scaled back |
| `grain` | ffmpeg, `-denoise-noise-level 30` on a noisy drawing (film grain) | ffmpeg |
| `alpha-420` | sharp, quality 80 | ffmpeg |
| `alpha-444`, `odd-33x65-alpha` | sharp, quality 80 | sharp |
| `lossless`, `lossless-alpha` (identity matrix) | sharp, `lossless: true` | sharp |
| `irot-*`, `imir-*`, `grid-2x2` | AV1 pictures from ffmpeg in a container written by `make.py` (4:4:4) | sharp, which turns, mirrors and joins them |
| `anim`, `square-anim-72`, `anim-10bit`, `anim-grain` | ffmpeg avif muxer, one key frame | ffmpeg (dav1d) |
| `anim-alpha` | the same, with a second grey track from `alphaextract` | ffmpeg |
| `anim-vfr` | the same; frames show 40, 200, 30, 500 and 120 ms | ffmpeg |
| `anim-inter` | the same, with a 19-frame look-ahead (predicted and hidden frames) | ffmpeg |
| `still-and-track` | `anim` with its still item pointed at an all-magenta picture | `anim.png` |
| `clap`, `clap-irot`, `grid-alpha` | `make.py`'s container (4:4:4) | sharp (Edge ignores `clap`) |
| `grid-tile-alpha`, `overlay` | `make.py`'s container; we refuse both (Edge draws both) | none |
| `tag-p3`, `tag-bt2020`, `tag-pq`, `tag-hlg` | ffmpeg, lossless 10-bit 4:4:4 flat colours | Edge (`node browser.js`) |
| `p3-420`, `p3-alpha` | ffmpeg's AV1 in `make.py`'s container, tagged Display P3 | Edge |

"ffmpeg" references are dav1d's pictures converted by zimg with bilinear, centred chroma, which is
what a browser shows for 4:2:0 and 4:2:2. libheif repeats chroma samples instead, so it is only the
reference where chroma has full resolution. zimg refuses odd sizes, so `odd-33x65-420` is blended
by `make.py` itself (the same sums agree with zimg to one level on the even-sized files).
