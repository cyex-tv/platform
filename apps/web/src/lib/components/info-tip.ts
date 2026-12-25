type Box = { left: number; top: number; right: number; bottom: number; height: number };
type Size = { width: number; height: number };
/** The gap a tip keeps from the window's edge, and from its icon. */
const EDGE = 8;
const GAP = 4;

/** Where an icon's text goes: right of the icon, centred on it; under it (or over it, at the bottom) when the right has no room. */
export function tipPlace(icon: Box, tip: Size, view: Size): { left: number; top: number } {
  const clamp = (v: number, max: number) => Math.max(EDGE, Math.min(v, max - EDGE));
  if (icon.right + GAP + tip.width <= view.width - EDGE) {
    return { left: icon.right + GAP, top: clamp(icon.top + icon.height / 2 - tip.height / 2, view.height - tip.height) };
  }
  const under = icon.bottom + GAP;
  return { left: clamp(icon.left, view.width - tip.width), top: under + tip.height <= view.height - EDGE ? under : Math.max(EDGE, icon.top - GAP - tip.height) };
}
