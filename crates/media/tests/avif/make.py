"""Writes the AVIF test files and their references. Run from anywhere: python make.py
Needs Python with Pillow and numpy, ffmpeg with libaom, and sharp (apps/web/node_modules)."""

import struct, subprocess, sys, tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
WEB = HERE.parents[3] / "apps" / "web"
TMP = Path(tempfile.mkdtemp(prefix="avif-make-"))


def run(*args, cwd=None):
    subprocess.run([str(a) for a in args], check=True, cwd=cwd)


def ffmpeg(*args):
    run("ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args)


def sharp(script, *args):
    run("node", "-e", "const sharp=require('sharp');const a=process.argv.slice(1);" + script, *args, cwd=WEB)


def picture(w, h, step=0, alpha=False, grey=False):
    """Our own art: two gradients, a disc and a square that move with `step`, and a letter-like shape."""
    y, x = np.mgrid[0:h, 0:w].astype(np.float64)
    rgb = np.stack([40 + 180 * x / max(w - 1, 1), 40 + 180 * y / max(h - 1, 1), 200 - 150 * x / max(w - 1, 1)], -1)
    img = Image.fromarray(rgb.round().astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img)
    r = max(min(w, h) // 4, 3)
    cx = (w // 4 + step * w // 8) % w
    d.ellipse([cx - r, h // 2 - r, cx + r, h // 2 + r], fill=(240, 200, 30))
    d.rectangle([w * 5 // 8, h // 8 + step * 3, w * 7 // 8, h // 2 + step * 3], fill=(30, 120, 220))
    # A "T", so that a turn or a mirror can't pass unnoticed.
    if min(w, h) >= 16:
        d.rectangle([2, 2, w // 3, 2 + h // 12], fill=(255, 255, 255))
        d.rectangle([2 + w // 8, 2, 2 + w // 8 + w // 16, h // 3], fill=(255, 255, 255))
    if grey:
        img = img.convert("L")
    if alpha:
        a = Image.fromarray(np.clip(255 * (x + y) / (w + h - 2) * 1.3, 0, 255).round().astype(np.uint8), "L")
        ImageDraw.Draw(a).ellipse([cx - r, h // 2 - r, cx + r, h // 2 + r], fill=255)
        ImageDraw.Draw(a).rectangle([0, h * 3 // 4, w // 4, h - 1], fill=0)
        img = img.convert("RGBA")
        img.putalpha(a)
    return img


# libaom only writes film grain when it finds noise to take away.
GRAIN = ["-denoise-noise-level", "30", "-denoise-block-size", "16"]


def noisy(img, seed=1):
    a = np.asarray(img, dtype=np.float64) + np.random.default_rng(seed).normal(0, 6, (img.height, img.width, 1))
    return Image.fromarray(np.clip(a, 0, 255).round().astype(np.uint8), "RGB")


def source(name, img):
    p = TMP / f"{name}.png"
    img.save(p)
    return p


MATRIX = {"bt709": "bt709", "bt601": "smpte170m"}


def yuv(fmt, matrix="bt709", full=False):
    """The filter and tags that turn RGB into `fmt` with a stated matrix and range."""
    rng = "pc" if full else "tv"
    vf = f"scale=out_color_matrix={MATRIX[matrix]}:out_range={rng}:flags=accurate_rnd+full_chroma_int+bitexact,format={fmt},setparams=range={rng}:colorspace={MATRIX[matrix]}"
    tags = ["-color_range", rng, "-colorspace", MATRIX[matrix], "-color_primaries", "bt709", "-color_trc", "iec61966-2-1"]
    return vf, tags


def aom(still):
    return ["-c:v", "libaom-av1", "-cpu-used", "4", "-b:v", "0"] + (["-still-picture", "1"] if still else [])


def ff_still(name, img, fmt, crf=18, matrix="bt709", full=False, extra=()):
    vf, tags = yuv(fmt, matrix, full)
    ffmpeg("-i", source(name, img), "-vf", vf, *tags, *aom(True), "-crf", str(crf), *extra,
           "-frames:v", "1", HERE / f"{name}.avif")


def ref_still(name):
    """libheif (through sharp) decodes the file; it applies the grid, the turn and the mirror.
    Only for full-resolution chroma: libheif repeats chroma samples, browsers blend them."""
    sharp("sharp(a[0]).toColourspace('srgb').png({compressionLevel:9,adaptiveFiltering:true}).toFile(a[1])",
          HERE / f"{name}.avif", HERE / f"{name}.png")


# zimg's bilinear upsampling of centred chroma, then the file's own matrix and range: what a
# browser shows for 4:2:0 and 4:2:2.
ZIMG = "zscale=filter=bilinear:chromalin=center:matrix=gbr:range=full:dither=none,format=gbrp,format=rgb24"


def ref_frames(name, alpha=False, animated=True):
    """ffmpeg (dav1d) decodes every frame; the reference is one strip, frames top to bottom."""
    src = HERE / f"{name}.avif"
    info = subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_entries", "stream=index,nb_frames", "-of", "csv=p=0", str(src)], text=True)
    streams = [line.split(",") for line in info.split()]
    # An animated file also lists its still "primary item"; the movie tracks have more than one frame.
    tracks = [int(s[0]) for s in streams if not animated or (s[1].isdigit() and int(s[1]) > 1)]
    out = TMP / f"{name}-frames"
    out.mkdir()
    ffmpeg("-i", src, "-map", f"0:{tracks[0]}", "-vf", ZIMG, "-fps_mode", "passthrough", out / "c%03d.png")
    if alpha:
        ffmpeg("-i", src, "-map", f"0:{tracks[1]}", "-vf", "format=gray", "-fps_mode", "passthrough", out / "a%03d.png")
    frames = [Image.open(p).convert("RGB") for p in sorted(out.glob("c*.png"))]
    if alpha:
        for f, p in zip(frames, sorted(out.glob("a*.png"))):
            f.putalpha(Image.open(p).convert("L"))
    w, h = frames[0].size
    strip = Image.new(frames[0].mode, (w, h * len(frames)))
    for i, f in enumerate(frames):
        strip.paste(f, (0, i * h))
    strip.save(HERE / f"{name}.png", optimize=True)


def ref_odd(name, w, h):
    """The same for an odd-sized 8-bit limited BT.709 4:2:0 picture, which zimg refuses: dav1d's
    planes, blended 3:1 each way here."""
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(HERE / f"{name}.avif"),
                                   "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
    d = np.frombuffer(raw, np.uint8).astype(np.float64)
    cw, ch = (w + 1) // 2, (h + 1) // 2
    planes = [d[:w * h].reshape(h, w)]
    for n in range(2):
        c = d[w * h + n * cw * ch:][:cw * ch].reshape(ch, cw)
        for axis in (0, 1):
            a = np.moveaxis(c, axis, 0)
            before, after = np.concatenate([a[:1], a[:-1]]), np.concatenate([a[1:], a[-1:]])
            both = np.stack([(3 * a + before) / 4, (3 * a + after) / 4], 1).reshape((-1,) + a.shape[1:])
            c = np.moveaxis(both, 0, axis)
        planes.append((c[:h, :w] - 128) * 255 / 224)
    y, u, v = (planes[0] - 16) * 255 / 219, planes[1], planes[2]
    rgb = np.stack([y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u], -1)
    Image.fromarray(np.clip(rgb + 0.5, 0, 255).astype(np.uint8), "RGB").save(HERE / f"{name}.png", optimize=True)


def grey_limited(name, img):
    """10-bit grey in limited range. The values are scaled here: swscale leaves grey in full range
    whatever it is told. The reference is dav1d's values scaled back (libheif ignores the range)."""
    raw = TMP / f"{name}.gray"
    (64 + np.asarray(img, dtype=np.float64) * 876 / 255).round().astype("<u2").tofile(raw)
    ffmpeg("-f", "rawvideo", "-pix_fmt", "gray10le", "-video_size", f"{img.width}x{img.height}", "-i", raw,
           "-vf", "setparams=range=tv:colorspace=bt709", "-color_range", "tv", "-colorspace", "bt709",
           *aom(True), "-crf", "18", "-frames:v", "1", HERE / f"{name}.avif")
    out = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(HERE / f"{name}.avif"),
                                   "-f", "rawvideo", "-pix_fmt", "gray10le", "-"])
    y = np.frombuffer(out, "<u2").reshape(img.height, img.width).astype(np.float64)
    Image.fromarray(np.clip((y - 64) * 255 / 876 + 0.5, 0, 255).astype(np.uint8), "L").save(
        HERE / f"{name}.png", optimize=True)


def animation(name, n, fmt="yuv420p", alpha=False, delays=None, crf=28, extra=(), size=(48, 32), full=False, noise=False):
    d = TMP / f"{name}-src"
    d.mkdir()
    for i in range(n):
        img = picture(*size, step=i, alpha=alpha)
        (noisy(img, i) if noise else img).save(d / f"{i:03d}.png")
    vf, tags = yuv(fmt, "bt709", full)
    delays = delays or [100] * n
    # Frame i starts where the ones before it ended (milliseconds).
    starts = [sum(delays[:i]) for i in range(n)]
    expr = "+".join(f"eq(N,{i})*{s}" for i, s in enumerate(starts))
    timing = f"settb=1/1000,setpts='{expr}'"
    inp = ["-framerate", "10", "-i", d / "%03d.png"]
    common = [*tags, *aom(False), "-crf", str(crf), "-g", "300", "-fps_mode", "passthrough",
              "-enc_time_base", "1:1000", "-video_track_timescale", "1000", *extra]
    if alpha:
        graph = (f"[0:v]split[c0][a0];[c0]{vf},{timing}[c];"
                 f"[a0]alphaextract,scale=out_range=pc,format=gray,setparams=range=pc:colorspace=bt709,{timing}[a]")
        ffmpeg(*inp, "-filter_complex", graph, "-map", "[c]", "-map", "[a]", *common,
               "-bsf:v", f"setts=duration='if(eq(N,{n - 1}),{delays[-1]},DURATION)'", "-loop", "0",
               HERE / f"{name}.avif")
    else:
        ffmpeg(*inp, "-vf", f"{vf},{timing}", *common,
               "-bsf:v", f"setts=duration='if(eq(N,{n - 1}),{delays[-1]},DURATION)'", "-loop", "0",
               HERE / f"{name}.avif")
    ref_frames(name, alpha)


# ---- our own container, for what neither encoder writes: grid, irot, imir ----

def box(kind, *body, version=None, flags=0):
    data = b"".join(body)
    if version is not None:
        data = struct.pack(">I", version << 24 | flags) + data
    return struct.pack(">I4s", 8 + len(data), kind.encode()) + data


def av1_item(name, img, fmt="yuv444p", full=False):
    """One AV1 still picture from libaom: its bytes and its av1C box."""
    ff_still(name, img, fmt, full=full)
    avif = HERE / f"{name}.avif"
    raw = avif.read_bytes()
    at = raw.index(b"av1C")
    config = raw[at - 4:at - 4 + struct.unpack(">I", raw[at - 4:at])[0]]
    obu = TMP / f"{name}.obu"
    ffmpeg("-i", avif, "-map", "0:v:0", "-c", "copy", "-f", "obu", obu)
    avif.unlink()
    return obu.read_bytes(), config


COLR = box("colr", b"nclx", struct.pack(">HHHB", 1, 13, 1, 0))


def ispe(w, h):
    return box("ispe", struct.pack(">II", w, h), version=0)


def heif(path, items, primary, props, assoc, refs=()):
    """`items`: (id, type, data, hidden); `assoc`: id -> [(property index from 1, essential)];
    `refs`: (kind, from id, [to ids])."""
    def meta(offsets):
        iloc = b"".join(struct.pack(">HHHII", i, 0, 1, offsets[i], len(d)) for i, _, d, _ in items)
        infe = [box("infe", struct.pack(">HH4s", i, 0, t.encode()), b"\0", version=2, flags=int(h))
                for i, t, _, h in items]
        links = [box(kind, struct.pack(">HH", a, len(to)), b"".join(struct.pack(">H", i) for i in to))
                 for kind, a, to in refs]
        iref = [box("iref", *links, version=0)] if links else []
        ipma = b"".join(struct.pack(">HB", i, len(p)) + bytes((0x80 if e else 0) | n for n, e in p)
                        for i, p in sorted(assoc.items()))
        return box("meta",
                   box("hdlr", struct.pack(">I4s12x", 0, b"pict"), b"\0", version=0),
                   box("pitm", struct.pack(">H", primary), version=0),
                   box("iloc", struct.pack(">BBH", 0x44, 0, len(items)), iloc, version=0),
                   box("iinf", struct.pack(">H", len(items)), *infe, version=0),
                   *iref,
                   box("iprp", box("ipco", *props), box("ipma", struct.pack(">I", len(assoc)), ipma, version=0)),
                   version=0)

    ftyp = box("ftyp", b"avif", struct.pack(">I", 0), b"avifmif1miaf")
    at = len(ftyp) + len(meta({i: 0 for i, *_ in items})) + 8
    offsets = {}
    for i, _, d, _ in items:
        offsets[i] = at
        at += len(d)
    path.write_bytes(ftyp + meta(offsets) + box("mdat", *[d for _, _, d, _ in items]))


def turned(name, img, angle=None, axis=None):
    data, config = av1_item(name, img)
    props = [ispe(*img.size), box("pixi", bytes([3, 8, 8, 8]), version=0), config, COLR]
    assoc = [(1, False), (2, False), (3, True), (4, False)]
    if angle is not None:
        props.append(box("irot", bytes([angle])))
        assoc.append((len(props), True))
    if axis is not None:
        props.append(box("imir", bytes([axis])))
        assoc.append((len(props), True))
    heif(HERE / f"{name}.avif", [(1, "av01", data, False)], 1, props, {1: assoc})
    ref_still(name)


def grid(name, img, tile, cols, rows):
    w, h = img.size
    tw, th = tile
    canvas = Image.new("RGB", (tw * cols, th * rows))
    canvas.paste(img, (0, 0))
    items, config = [], None
    for n in range(cols * rows):
        x, y = (n % cols) * tw, (n // cols) * th
        data, config = av1_item(f"{name}-tile{n}", canvas.crop((x, y, x + tw, y + th)))
        items.append((n + 2, "av01", data, True))
    head = struct.pack(">BBBBHH", 0, 0, rows - 1, cols - 1, w, h)
    props = [ispe(tw, th), box("pixi", bytes([3, 8, 8, 8]), version=0), config, COLR, ispe(w, h)]
    assoc = {i: [(1, False), (2, False), (3, True), (4, False)] for i, *_ in items}
    assoc[1] = [(5, False), (2, False), (4, False)]
    heif(HERE / f"{name}.avif", [(1, "grid", head, False), *items], 1, props, assoc, refs=[("dimg", 1, [i for i, *_ in items])])
    ref_still(name)


def sharp_still(name, img, opts):
    sharp(f"sharp(a[0]).avif({opts}).toFile(a[1])", source(name, img), HERE / f"{name}.avif")
    ref_still(name)


def still_and_track():
    """`anim` with its still item pointed at another picture (all magenta), so that one can tell
    which of the two a reader shows. The main brand stays `avis`."""
    still, _ = av1_item("magenta", Image.new("RGB", (48, 32), (255, 0, 255)), "yuv420p")
    d = bytearray((HERE / "anim.avif").read_bytes())
    at = d.index(b"iloc") + 4
    # version and flags, sizes (4+4, no base), one item: id, data reference, one extent.
    assert d[at:at + 8] == bytes.fromhex("0000000044000001") and d[at + 8:at + 14] == bytes.fromhex("000100000001")
    d[at + 14:at + 22] = struct.pack(">II", len(d) + 8, len(still))
    (HERE / "still-and-track.avif").write_bytes(bytes(d) + box("mdat", still))


# ---- clap, alpha in pieces, overlay, colour tags: `python make.py extras` writes only these ----

def plain():
    return [(1, False), (2, False), (3, True), (4, False)]


def clapped(name, angle=None):
    """A 64x48 picture cut to the 40x30 at (4, 3), then perhaps turned."""
    data, config = av1_item(name, picture(64, 48))
    # Width, height, then how far the middle of the cut lies from the middle of the picture.
    clap = box("clap", struct.pack(">IIIIiIiI", 40, 1, 30, 1, 4 - 12, 1, 3 - 9, 1))
    props = [ispe(64, 48), box("pixi", bytes([3, 8, 8, 8]), version=0), config, COLR, clap]
    assoc = plain() + [(5, True)]
    if angle is not None:
        props.append(box("irot", bytes([angle])))
        assoc.append((6, True))
    heif(HERE / f"{name}.avif", [(1, "av01", data, False)], 1, props, {1: assoc})
    ref_still(name)  # libheif cuts to `clap`; Edge ignores it


ALPHA = box("auxC", b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0", version=0)


def grey_item(name, img):
    """An alpha tile: grey, full range."""
    data, config = av1_item(name, img, "gray", full=True)
    return data, config


def grid_alpha(name, per_tile):
    """Two 64x64 tiles, 100x64 shown, with alpha: as a second grid (which browsers read), or, with
    `per_tile`, as an alpha picture hung on each tile."""
    colour = picture(128, 64)
    alpha = picture(128, 64, alpha=True).getchannel("A")
    items, configs, alphas = [], [], []
    for n in range(2):
        part = (64 * n, 0, 64 * n + 64, 64)
        data, config = av1_item(f"{name}-c{n}", colour.crop(part))
        items.append((2 + n, "av01", data, True))
        configs.append(config)
        data, config = grey_item(f"{name}-a{n}", alpha.crop(part))
        alphas.append((5 + n, "av01", data, True))
        configs.append(config)
    head = struct.pack(">BBBBHH", 0, 0, 0, 1, 100, 64)
    # 1 ispe tile, 2 pixi, 3 colour av1C, 4 colr, 5 ispe whole, 6 alpha av1C, 7 grey pixi, 8 auxC.
    props = [ispe(64, 64), box("pixi", bytes([3, 8, 8, 8]), version=0), configs[0], COLR, ispe(100, 64),
             configs[1], box("pixi", bytes([1, 8]), version=0), ALPHA]
    tile = [(1, False), (7, False), (6, True), (8, True)]
    assoc = {1: [(5, False), (2, False), (4, False)], 2: plain(), 3: plain(), 5: tile, 6: tile}
    items = [(1, "grid", head, False), *items, *alphas]
    refs = [("dimg", 1, [2, 3])]
    if per_tile:
        refs += [("auxl", 5, [2]), ("auxl", 6, [3])]
    else:
        items.append((4, "grid", head, True))
        assoc[4] = [(5, False), (7, False), (8, True)]
        refs += [("dimg", 4, [5, 6]), ("auxl", 4, [1])]
    heif(HERE / f"{name}.avif", sorted(items), 1, props, assoc, refs=refs)
    if not per_tile:
        ref_still(name)


def overlay(name):
    """Two pictures laid over a canvas (`iovl`)."""
    a, config = av1_item(f"{name}-a", picture(64, 64))
    b, _ = av1_item(f"{name}-b", picture(64, 64, step=2))
    head = struct.pack(">BB4HHHhhhh", 0, 0, 0, 0, 0, 0xFFFF, 96, 64, 0, 0, 32, 0)
    props = [ispe(64, 64), box("pixi", bytes([3, 8, 8, 8]), version=0), config, COLR, ispe(96, 64)]
    assoc = {1: [(5, False), (2, False), (4, False)], 2: plain(), 3: plain()}
    heif(HERE / f"{name}.avif", [(1, "iovl", head, False), (2, "av01", a, True), (3, "av01", b, True)], 1,
         props, assoc, refs=[("dimg", 1, [2, 3])])


def p3(name, img):
    """Display P3 (primaries 12, sRGB curve), full range, 4:2:0, perhaps with alpha."""
    vf, _ = yuv("yuv420p", full=True)
    ffmpeg("-i", source(name, img.convert("RGB")), "-vf", vf, *aom(True), "-crf", "12",
           "-frames:v", "1", HERE / f"{name}.avif")
    raw = (HERE / f"{name}.avif").read_bytes()
    at = raw.index(b"av1C")
    config = raw[at - 4:at - 4 + struct.unpack(">I", raw[at - 4:at])[0]]
    obu = TMP / f"{name}.obu"
    ffmpeg("-i", HERE / f"{name}.avif", "-map", "0:v:0", "-c", "copy", "-f", "obu", obu)
    w, h = img.size
    colr = box("colr", b"nclx", struct.pack(">HHHB", 12, 13, 1, 0x80))
    props = [ispe(w, h), box("pixi", bytes([3, 8, 8, 8]), version=0), config, colr]
    items, assoc, refs = [(1, "av01", obu.read_bytes(), False)], {1: plain()}, []
    if img.mode == "RGBA":
        data, config = grey_item(f"{name}-a", img.getchannel("A"))
        items.append((2, "av01", data, True))
        props += [config, box("pixi", bytes([1, 8]), version=0), ALPHA]
        assoc[2] = [(1, False), (6, False), (5, True), (7, True)]
        refs = [("auxl", 2, [1])]
    heif(HERE / f"{name}.avif", items, 1, props, assoc, refs=refs)


def extras():
    still_and_track()
    clapped("clap")
    clapped("clap-irot", angle=1)
    grid_alpha("grid-alpha", per_tile=False)
    grid_alpha("grid-tile-alpha", per_tile=True)
    overlay("overlay")
    p3("p3-420", picture(64, 48))
    see_through = picture(64, 48, alpha=True)
    # Not below 160: a canvas keeps colour premultiplied, and loses it under faint alpha.
    see_through.putalpha(see_through.getchannel("A").point(lambda a: max(a, 160)))
    p3("p3-alpha", see_through)
    # tag-*.avif: eight flat colours, 10-bit 4:4:4, lossless, one per pair of columns, tagged P3,
    # BT.2020, PQ and HLG. Their references, and the P3 ones', are what Edge paints for them
    # (`node browser.js`).


def main():
    if "extras" in sys.argv:
        return extras()
    for old in [*HERE.glob("*.avif"), *HERE.glob("*.png")]:
        if not old.name.startswith("tag-"):
            old.unlink()

    # Stills from libaom through ffmpeg.
    for name, fmt, kw in [
        ("still-420-limited", "yuv420p", {}),
        ("still-444-limited", "yuv444p", {}),
        ("still-420-full", "yuv420p", {"full": True}),
        ("still-444-full-601", "yuv444p", {"full": True, "matrix": "bt601"}),
        ("still-422", "yuv422p", {}),
        ("still-10bit-420", "yuv420p10le", {}),
        ("still-10bit-444-full", "yuv444p10le", {"full": True}),
        ("still-12bit", "yuv420p12le", {}),
    ]:
        ff_still(name, picture(64, 48), fmt, **kw)
        if "444" in fmt:
            ref_still(name)
        else:
            ref_frames(name, animated=False)
    ff_still("odd-33x65-420", picture(33, 65), "yuv420p")
    ref_odd("odd-33x65-420", 33, 65)
    ff_still("odd-1x1", picture(1, 1), "yuv444p")
    ref_still("odd-1x1")
    ff_still("grey", picture(64, 48, grey=True), "gray", full=True)
    ref_still("grey")
    grey_limited("grey-10bit-limited", picture(64, 48, grey=True))
    ff_still("grain", noisy(picture(96, 64)), "yuv420p", crf=30, extra=GRAIN)
    ref_frames("grain", animated=False)

    # Square, and big enough for a badge: the API and worker tests use these two.
    ff_still("square-72", picture(72, 72), "yuv420p")
    ref_frames("square-72", animated=False)
    animation("square-anim-72", 4, size=(72, 72))

    # Stills from sharp (libheif + aom): alpha, and lossless with the identity matrix.
    sharp_still("alpha-420", picture(64, 48, alpha=True), "{quality:80,chromaSubsampling:'4:2:0'}")
    ref_frames("alpha-420", alpha=True, animated=False)
    sharp_still("alpha-444", picture(64, 48, alpha=True), "{quality:80,chromaSubsampling:'4:4:4'}")
    sharp_still("lossless", picture(64, 48), "{lossless:true}")
    sharp_still("lossless-alpha", picture(64, 48, alpha=True), "{lossless:true}")
    sharp_still("odd-33x65-alpha", picture(33, 65, alpha=True), "{quality:80}")

    # Turned, mirrored and tiled, in our own container.
    turned("irot-90", picture(64, 48), angle=1)
    turned("irot-180", picture(64, 48), angle=2)
    turned("irot-270", picture(64, 48), angle=3)
    turned("imir-0", picture(64, 48), axis=0)
    turned("imir-1", picture(64, 48), axis=1)
    turned("irot-imir", picture(64, 48), angle=1, axis=1)
    grid("grid-2x2", picture(120, 100), (64, 64), 2, 2)

    # Animations from libaom through ffmpeg. -g 300 keeps one key frame: the rest are predicted.
    animation("anim", 6)
    animation("anim-alpha", 6, alpha=True)
    animation("anim-vfr", 5, delays=[40, 200, 30, 500, 120])
    animation("anim-10bit", 4, fmt="yuv420p10le")
    animation("anim-inter", 12, extra=["-lag-in-frames", "19", "-auto-alt-ref", "1"])
    animation("anim-grain", 4, extra=GRAIN, size=(64, 48), noise=True)
    extras()


if __name__ == "__main__":
    main()
