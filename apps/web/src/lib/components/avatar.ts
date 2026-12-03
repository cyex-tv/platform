// cyex.tv profile pictures (ADR 0051): `…/avatars/<sha256>/<n>x.webp`, and for one that moves a
// still first frame beside it, `<n>x_static.webp`. Pure, so it is tested.

const ANIMATED = /\/avatars\/[0-9a-f]{64}\/(\d+x)\.webp$/;

/** The still first frame of a cyex.tv picture URL; null for anything else (a Twitch or Kick picture, or a still already). */
export function stillOf(src: string | null | undefined): string | null {
  if (!src) return null;
  const m = src.match(ANIMATED);
  return m ? src.replace(ANIMATED, (all, stem: string) => all.replace(`${stem}.webp`, `${stem}_static.webp`)) : null;
}

/** "8 MB", "2048 px", "250 frames", "15 s": the limits in one hint line. */
export function limitsLine(l: { maxBytes: number; maxSide: number; maxFrames: number; maxDurationMs: number }): string {
  const mb = Math.round(l.maxBytes / (1024 * 1024));
  return `PNG, GIF, WebP or JPEG, up to ${mb} MB and ${l.maxSide} px a side. Animated: up to ${l.maxFrames} frames and ${Math.round(l.maxDurationMs / 1000)} seconds. Pictures that aren't square are cropped to the centre.`;
}
