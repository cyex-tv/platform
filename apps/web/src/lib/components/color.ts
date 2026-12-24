// Colour maths for ColorPicker: `#rrggbb` to hue (0 to 360), saturation and brightness (0 to 1), and back.
export type Hsv = { h: number; s: number; v: number };

export const clamp = (n: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, n));

export function hexToHsv(hex: string): Hsv {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  let h = 0;
  if (d) {
    if (max === r) h = ((g - b) / d + 6) % 6;
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
  }
  return { h: h * 60, s: max ? d / max : 0, v: max };
}

export function hsvToHex({ h, s, v }: Hsv): string {
  const f = (n: number) => {
    const k = (n + h / 60) % 6;
    return Math.round((v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255)
      .toString(16)
      .padStart(2, '0');
  };
  return `#${f(5)}${f(3)}${f(1)}`;
}

/** Where the picker's handles go for `hex`: a grey has no hue and black no saturation, so those stay where they were. */
export function follow(hex: string, was: Hsv): Hsv {
  if (hsvToHex(was) === hex) return was;
  const next = hexToHsv(hex);
  return { h: next.s === 0 ? was.h : next.h, s: next.v === 0 ? was.s : next.s, v: next.v };
}
