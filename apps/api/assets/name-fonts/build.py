"""Makes the name fonts (docs/adr/0094-name-fonts.md).

    pip install "fonttools[woff]==4.69.1"
    python build.py [folder with the originals, <id>.woff2 each]

Each comes from Google Fonts with just the characters of a login (A-Z, a-z, 0-9, _). They are
drawn at very different sizes, and not only as a whole: one has capitals twice as tall as its
small letters, another tails twice as long. So that every font can stand in for ordinary text at
the same font size, each group of characters is brought to the same lines, in the file itself:

  - small letters, capitals and digits each get one size and one shift per font, so they stand on
    the baseline and reach the same height, and the letters of a group keep their proportions;
  - what sticks out (the stem of a b, the tail of a g, the dot of an i) gets shorter, longer or
    moves, the rest of the letter stays;
  - a letter still off its line by a hundredth is brought to it on its own;
  - capitals that became a lot smaller get back the thickness of their strokes;
  - one ascent and descent for all, so a line never changes height when a name gets its font;
  - our own name (most of the licences reserve theirs), with the copyright and licence kept.
"""
import math
import re
import sys
import urllib.request
from pathlib import Path
from statistics import median

from fontTools import subset
from fontTools.misc.bezierTools import splitQuadraticAtT
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.scaleUpem import scale_upem

HERE = Path(__file__).parent
CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_"
EM = 1000
# The lines, as shares of the font size: about where the usual interface fonts have them.
SMALL, CAPITAL, STEM, CROSS, DEEP, BAR = 0.54, 0.70, 0.75, 0.71, -0.215, -0.06
# The box around the letters, the same in every font. A paint fills just this box.
ASCENT, DESCENT = 0.97, 0.25

# id: our name, the font it is, its folder in google/fonts, and what it needs beyond the rules.
FONTS = {
    "bubble": ("Bubble", "Titan One", "titanone", {}),
    "retro": ("Retro", "Righteous", "righteous", {}),
    "brush": ("Brush", "Kaushan Script", "kaushanscript", {"lean": 0.36}),
    "script": ("Script", "Pacifico", "pacifico", {"stem": 0.765, "deep": -0.22, "t": 0.718, "lean": 0.27, "soft": 40, "above": 0, "keep": -0.02, "below": 0, "keep_low": -0.02}),
    # One size for the whole font: its letters are drawn on one grid of pixels.
    "pixel": ("Pixel", "Jersey 10", "jersey10", {"whole": True}),
    "gothic": ("Gothic", "Pirata One", "pirataone", {}),
    "metal": ("Metal", "Metal Mania", "metalmania", {"caps": True}),
    "elegant": ("Elegant", "Abril Fatface", "abrilfatface", {"ear": "g"}),
    "slab": ("Slab", "Alfa Slab One", "alfaslabone", {}),
}

FLAT_SMALL = "acemnorsuvwxz"
FLAT_CAPITAL = "ABDEFHIKLMNPRTUVWXYZ"
DIGITS = "0123456789"


def contours(glyphset, name):
    """The outline as closed lists of quadratic pieces (start, control, end)."""
    pen = DecomposingRecordingPen(glyphset)
    glyphset[name].draw(pen)
    out, at, start = [], None, None
    for op, pts in pen.value:
        if op == "moveTo":
            out.append([])
            at = start = pts[0]
        elif op == "lineTo":
            out[-1].append((at, None, pts[0]))
            at = pts[0]
        elif op == "qCurveTo":
            if pts[-1] is None:  # Only control points: start between the last and the first.
                pts = list(pts[:-1])
                at = start = ((pts[-1][0] + pts[0][0]) / 2, (pts[-1][1] + pts[0][1]) / 2)
                out.append([])
                pts.append(start)
            for i, c in enumerate(pts[:-1]):
                end = pts[-1] if i == len(pts) - 2 else ((c[0] + pts[i + 1][0]) / 2, (c[1] + pts[i + 1][1]) / 2)
                out[-1].append((at, c, end))
                at = end
        elif op == "closePath" and at != start:
            out[-1].append((at, None, start))
    return [[s for s in c if s[0] != s[2] or s[1]] for c in out if c]


def apply(shape, f):
    return [[tuple(p and f(*p) for p in s) for s in c] for c in shape]


def finer(shape, n=4):
    """Curves in `n` parts, so bending the space around them keeps them smooth."""
    ts = [i / n for i in range(1, n)]
    return [[part for a, c, b in ring for part in (splitQuadraticAtT(a, c, b, *ts) if c else [(a, None, b)])] for ring in shape]


def reach(shape):
    ys = [y for ring in shape for a, c, b in ring for y in ((a[1], b[1]) if not c else [p[1] for q in splitQuadraticAtT(a, c, b, *[i / 8 for i in range(1, 8)]) for p in (q[0], q[2])])]
    return min(ys), max(ys)


def shorten(lo, hi, by, soft):
    """
    A map of heights: nothing changes up to `lo`, what lies between `lo` and `hi` gets `by`
    shorter, and what is above moves down as it is. Smooth at both ends, so curves stay curves.
    """
    steps = 400
    weights = [(1 - math.cos(2 * math.pi * (i + 0.5) / steps)) / 2 for i in range(steps)]
    # Even in the middle; the softer, the more it is spread out to the ends.
    flat = [min(1, w * soft) for w in weights]
    share = by / (hi - lo) / (sum(flat) / steps)
    if share > 0.92:
        raise ValueError(f"too much to take out: {share:.2f}")
    table, y = [lo], lo
    for w in flat:
        y += (hi - lo) / steps * (1 - share * w)
        table.append(y)

    def f(v):
        if v <= lo:
            return v
        if v >= hi:
            return v - by
        t = (v - lo) / (hi - lo) * steps
        i = min(int(t), steps - 1)
        return table[i] + (table[i + 1] - table[i]) * (t - i)

    return f


def thicken(shape, d):
    """Moves the outline out by `d` along its normals."""
    area = sum(a[0] * b[1] - b[0] * a[1] for ring in shape for a, _, b in ring)
    side = 1 if area < 0 else -1
    out = []
    for ring in shape:
        pts = [p for a, c, _ in ring for p in ((a, c) if c else (a,))]
        moved = []
        for i, p in enumerate(pts):
            def unit(q, r):
                x, y = r[0] - q[0], r[1] - q[1]
                n = math.hypot(x, y)
                return (x / n, y / n) if n > 1e-9 else None
            u, v = unit(pts[i - 1], p), unit(p, pts[(i + 1) % len(pts)])
            u, v = u or v, v or u
            nx, ny = -(u[1] + v[1]), u[0] + v[0]
            k = 1 + u[0] * v[0] + u[1] * v[1]
            k = max(k, 0.5)  # A sharp point doesn't shoot out.
            moved.append((p[0] + side * d * nx / k, p[1] + side * d * ny / k))
        it, new = iter(moved), []
        for a, c, _ in ring:
            new.append([next(it), next(it) if c else None, None])
        for i, s in enumerate(new):
            s[2] = new[(i + 1) % len(new)][0]
        out.append([tuple(s) for s in new])
    return out


def redraw(font, glyphs):
    glyf, hmtx = font["glyf"], font["hmtx"]
    for name, (shape, advance) in glyphs.items():
        pen = TTGlyphPen(None)
        r = lambda p: (round(p[0]), round(p[1]))
        for ring in shape:
            pen.moveTo(r(ring[0][0]))
            for _, c, b in ring:
                pen.qCurveTo(r(c), r(b)) if c else pen.lineTo(r(b))
            pen.closePath()
        g = pen.glyph(dropImpliedOnCurves=True)
        g.recalcBounds(glyf)
        glyf[name] = g
        hmtx[name] = (round(advance), getattr(g, "xMin", 0))


def sources(font):
    """Which characters each glyph stands for: a letter's other forms and joined letters too."""
    of = {n: chr(c) for c, n in font.getBestCmap().items() if chr(c) in CHARS}
    if "GSUB" in font:
        for _ in range(3):
            for lookup in font["GSUB"].table.LookupList.Lookup:
                for st in lookup.SubTable:
                    st = getattr(st, "ExtSubTable", st)
                    for a, b in getattr(st, "mapping", {}).items():
                        if a in of:
                            of.setdefault(b, of[a])
                    for a, sets in getattr(st, "ligatures", {}).items():
                        for lig in sets:
                            if a in of and all(c in of for c in lig.Component):
                                of.setdefault(lig.LigGlyph, of[a] + "".join(of[c] for c in lig.Component))
    return of


def even(font, need):
    glyphset, of = font.getGlyphSet(), sources(font)
    shapes = {n: contours(glyphset, n) for n in of}
    main = {of[n]: shapes[n] for n in font.getBestCmap().values() if n in of}

    def lines(chars):
        low, high = zip(*(reach(main[c]) for c in chars))
        return median(low), median(high)

    def group(chars, top):
        low, high = lines(chars)
        size = top * EM / (high - low)
        return size, -low * size

    small = group(FLAT_SMALL, SMALL)
    capital, digit = group(FLAT_CAPITAL, CAPITAL), group(DIGITS, CAPITAL)
    if need.get("whole"):
        # Halfway between fitting its small letters and its capitals.
        small = capital = digit = (math.sqrt(small[0] * capital[0]), 0)
    # Against the small letters: how much thinner a capital's strokes got, given back in part.
    stroke = need.get("stroke", 0.1) * EM
    stems = need.get("stem", STEM) * EM
    deep = need.get("deep", DEEP) * EM
    lean = need.get("lean", 0)  # Of leaning letters: what gets shorter moves along the stroke.
    out = {}
    for name, chars in of.items():
        first = chars[0]
        size, shift = capital if first in FLAT_CAPITAL + "CGJOQS" else digit if first in DIGITS else small
        shape = shapes[name]
        if not shape:
            continue
        shape = apply(shape, lambda x, y: (x * size, y * size + shift))
        thinner = 1 - size / small[0]
        if thinner > 0.1:
            d = thinner * stroke / 2
            shape = thicken(shape, d)
            low, high = 0, CAPITAL * EM  # The thicker outline goes back between the lines.
            k = (high - low) / (high - low + 2 * d)
            shape = apply(shape, lambda x, y: (x, (y + d) * k))
        if first == "_":
            top = reach(shape)[1]
            shape = apply(shape, lambda x, y: (x, y - top + BAR * EM))
        elif need.get("whole"):
            # One pixel more for stems and tails, so the letters stay on their grid.
            cell = small[0] * reach(main["x"])[1] / 8
            if first in "bdfhklij":
                shape = apply(shape, lambda x, y: (x, y + cell if y > 8.5 * cell else y))
            if first in "gjpqy":
                shape = apply(shape, lambda x, y: (x, y - cell if y < -1.5 * cell else y))
        else:
            low, high = reach(shape)
            soft = need.get("soft", 3)
            if need.get("caps") and first.islower():
                pass  # Small capitals: no stems and no tails.
            elif chars in ("i", "j"):
                # The dot is a ring of its own: it moves, whole.
                dots = [r for r in shape if reach([r])[0] > SMALL * EM * 0.98]
                if dots:
                    shape = [apply([r], lambda x, y: (x, y - high + stems))[0] if r in dots else r for r in shape]
            elif first in "bdfhklt":
                top = need.get("t", CROSS) * EM if first == "t" else stems
                if abs(high - top) > 0.005 * EM:
                    lo, hi = (SMALL + need.get("above", 0.02)) * EM * (0.9 if first == "t" else 1), high - need.get("keep", 0.10) * EM
                    if high < top:
                        lo, hi = SMALL * EM * 0.95, high - 0.02 * EM  # Longer: spread over all of the stem.
                    f = shorten(lo, hi, high - top, soft)
                    shape = apply(finer(shape), lambda x, y: (x - (y - f(y)) * lean, f(y)))
            tail = first in "fgjpqy" and not need.get("caps") and low < -0.05 * EM
            if low < deep - 0.005 * EM or (tail and low > deep + 0.005 * EM):
                lo, hi = need.get("below", 0.03) * EM, -low - need.get("keep_low", 0.08) * EM
                if low > deep:
                    lo, hi = 0, -low - 0.02 * EM
                g = shorten(lo, hi, deep - low, soft)
                shape = apply(finer(shape), lambda x, y: (x - (y + g(-y)) * lean, -g(-y)))
            # What is still off its line by more than a hundredth, letter by letter.
            top = CAPITAL * EM if first in DIGITS or first.isupper() else SMALL * EM if first in FLAT_SMALL + "gpqy" or need.get("caps") else None
            high = reach(shape)[1]
            if top and abs(high - top) > 0.008 * EM and first not in need.get("ear", ""):
                if high > top * 1.045:  # A spike or a flourish: only that gets lower.
                    lo = top * 0.8
                    k = (top * 1.012 - lo) / (high - lo)
                    shape = apply(finer(shape), lambda x, y: (x, lo + (y - lo) * k if y > lo else y))
                else:
                    k = top / high
                    shape = apply(shape, lambda x, y: (x, y * k if y > 0 else y))
        out[name] = (shape, font["hmtx"][name][0] * size)
    redraw(font, out)
    return small, capital, digit


def check(id, font):
    """Every character of the finished font against the lines; stops when one is off."""
    glyphset, cmap = font.getGlyphSet(), font.getBestCmap()
    at = {c: [v / EM for v in reach(contours(glyphset, cmap[ord(c)]))] for c in CHARS}
    need = FONTS[id][3]
    lines = {c: CAPITAL for c in CHARS if c.isupper() or c in DIGITS} | {c: SMALL for c in FLAT_SMALL + "gpqy"}
    lines |= {c: SMALL if need.get("caps") else CROSS if c == "t" else STEM for c in "bdfhijklt"}
    for c, top in lines.items():
        if abs(at[c][1] / top - 1) > 0.035 and c not in need.get("ear", ""):
            raise ValueError(f"{id}: {c} reaches {at[c][1]:.3f}, not {top}")
    for c in "gjpqy":
        if not need.get("caps") and abs(at[c][0] - DEEP) > 0.012:
            raise ValueError(f"{id}: the tail of {c} reaches {at[c][0]:.3f}, not {DEEP}")
    if abs(median(at[c][0] for c in FLAT_SMALL + FLAT_CAPITAL)) > 0.01:
        raise ValueError(f"{id}: doesn't stand on the baseline")
    for c, (low, high) in at.items():
        if low < -DESCENT - 0.003 or high > 0.8:
            raise ValueError(f"{id}: {c} reaches from {low:.3f} to {high:.3f}")


def build(id, source):
    title, _, _, need = FONTS[id]
    font = TTFont(source)
    options = subset.Options()
    options.layout_features = ["kern", "liga", "calt"]
    options.hinting = False  # Hints round heights to whole pixels, each font in its own way.
    options.notdef_outline = True
    options.name_IDs = ["*"]
    s = subset.Subsetter(options)
    s.populate(text=CHARS)
    s.subset(font)
    # As a whole first, by the small letters, so the space between letters goes with them.
    glyphset, cmap = font.getGlyphSet(), font.getBestCmap()
    low, high = zip(*(reach(contours(glyphset, cmap[ord(c)])) for c in FLAT_SMALL))
    scale_upem(font, round(EM * SMALL * font["head"].unitsPerEm / (median(high) - median(low))))
    font["head"].unitsPerEm = EM
    used = even(font, need)

    up, down = round(ASCENT * EM), round(DESCENT * EM)
    hhea, os2 = font["hhea"], font["OS/2"]
    hhea.ascent, hhea.descent, hhea.lineGap = up, -down, 0
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = up, -down, 0
    os2.usWinAscent, os2.usWinDescent = up, down
    os2.sxHeight, os2.sCapHeight = round(SMALL * EM), round(CAPITAL * EM)
    rights = font["name"].getDebugName(0)
    font["name"] = newTable("name")
    font["name"].names = []
    for i, text in {
        0: rights,
        1: f"cyex {title}",
        2: "Regular",
        3: f"cyex.tv:{id}",
        4: f"cyex {title}",
        5: "Version 2.000",
        6: f"cyex-{title}",
        13: "This Font Software is licensed under the SIL Open Font License, Version 1.1.",
        14: "https://openfontlicense.org",
    }.items():
        font["name"].setName(text, i, 3, 1, 0x409)
    font.flavor = "woff2"
    font.recalcTimestamp = False
    return font, used


def fetch(url):
    # The CSS names a WOFF2 file only for a browser that reads them.
    agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36"
    with urllib.request.urlopen(urllib.request.Request(url, headers={"user-agent": agent}), timeout=30) as res:
        return res.read()


def main():
    from io import BytesIO

    given = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    for id, (_, family, folder, _) in FONTS.items():
        if given:
            source = given / f"{id}.woff2"
        else:
            css = fetch(f"https://fonts.googleapis.com/css2?family={family.replace(' ', '+')}&text={CHARS}").decode()
            source = BytesIO(fetch(re.search(r"url\((https:[^)]+)\)", css)[1]))
            licence = fetch(f"https://raw.githubusercontent.com/google/fonts/main/ofl/{folder}/OFL.txt")
            (HERE / "licences" / f"{id}.txt").write_bytes(licence)
        font, used = build(id, source)
        check(id, font)
        path = HERE / f"{id}.woff2"
        font.save(path)
        print(f"{id:8} {path.stat().st_size:6}", " ".join(f"{s:.3f}{t:+.0f}" for s, t in used))


if __name__ == "__main__":
    main()
