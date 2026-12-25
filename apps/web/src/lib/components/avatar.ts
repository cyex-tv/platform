// cyex.tv profile pictures (ADR 0051): `…/avatars/<sha256>/<n>x.webp`, and for one that moves a
// still first frame beside it, `<n>x_static.webp`. A still picture has no `_static` file, so the
// still is asked for only when the picture is known to move: an account's one URL then ends in
// `#animated` (the API marks it), or the caller says so (`animated`, from the picture's files).
// Pure, so it is tested.

const MOVING = /(\/avatars\/[0-9a-f]{64}\/\d+x)\.webp(#animated)?$/;

/** The still first frame of a cyex.tv picture that moves; null for anything else (a still picture, a Twitch or Kick picture, or a still already). */
export function stillOf(src: string | null | undefined, animated = false): string | null {
  if (!src) return null;
  const m = src.match(MOVING);
  if (!m || !(animated || m[2])) return null;
  return src.slice(0, m.index) + `${m[1]}_static.webp`;
}

/** "8 MB", "2048 px", "250 frames", "15 s": the limits in one hint line. */
export function limitsLine(l: { maxBytes: number; maxSide: number; maxFrames: number; maxDurationMs: number }): string {
  const mb = Math.round(l.maxBytes / (1024 * 1024));
  return `GIF, PNG, APNG, JPEG, WebP or AVIF, up to ${mb} MB and ${l.maxSide} px a side. Animated: up to ${l.maxFrames} frames and ${Math.round(l.maxDurationMs / 1000)} seconds. Pictures that aren't square are cropped to the centre.`;
}
