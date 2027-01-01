// The shop page's layout (ADR 0119): rows of blocks that staff arrange, and the rest under them, on
// shelves or in one grid. Pure, and shared by the shop page and the page that arranges it. The
// numbers come from the API; `tidy` holds them to their limits again, as sizes are made from them.
export type Height = 'SMALL' | 'MEDIUM' | 'LARGE';
export type Rest = 'SHELVES' | 'GRID';
export type Block = { width: number; columns: number; itemIds: string[] };
export type Row = { height: Height; blocks: Block[] };
export type Layout = { version: number; rest: Rest; rows: Row[] };

export const MAX_ROWS = 50;
export const MAX_BLOCKS = 4;
export const MAX_ITEMS = 12;
export const MAX_COLUMNS = 4;
export const MIN_WIDTH = 20;

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, Math.round(Number.isFinite(n) ? n : min)));

/** Whole widths of at least MIN_WIDTH that add up to 100, as near to the given ones as that allows. */
export function evenOut(widths: readonly number[]): number[] {
  const n = widths.length;
  if (!n) return [];
  const safe = widths.map((w) => (Number.isFinite(w) && w > 0 ? w : 1));
  const sum = safe.reduce((a, b) => a + b, 0);
  const out = safe.map((w) => Math.max(MIN_WIDTH, Math.round((w / sum) * 100)));
  // What rounding and the minimum added or took comes from the widest, one percent at a time.
  for (let off = out.reduce((a, b) => a + b, 0) - 100; off !== 0; off -= Math.sign(off)) out[out.indexOf(Math.max(...out))] -= Math.sign(off);
  return out;
}

/** The layout with only `known` items, each once; blocks and rows left empty are gone, and the widths fill their row again. */
export function tidy(layout: Layout, known: ReadonlySet<string>): Layout {
  const seen = new Set<string>();
  const rows = layout.rows.slice(0, MAX_ROWS).flatMap((r): Row[] => {
    const blocks = r.blocks.slice(0, MAX_BLOCKS).flatMap((b): Block[] => {
      const itemIds = b.itemIds.filter((id) => known.has(id) && !seen.has(id) && seen.add(id)).slice(0, MAX_ITEMS);
      return itemIds.length ? [{ width: b.width, itemIds, columns: clamp(b.columns, 1, Math.min(MAX_COLUMNS, itemIds.length)) }] : [];
    });
    const widths = evenOut(blocks.map((b) => b.width));
    return blocks.length ? [{ height: r.height, blocks: blocks.map((b, i) => ({ ...b, width: widths[i] })) }] : [];
  });
  return { version: layout.version, rest: layout.rest, rows };
}

/** The page before staff saved a layout: the first item large, the next up to four in a group beside it, the rest on shelves. */
export function defaultLayout(ids: readonly string[]): Layout {
  if (!ids.length) return { version: 0, rest: 'SHELVES', rows: [] };
  const beside = ids.slice(1, ids.length >= 5 ? 5 : 3);
  const blocks: Block[] = [{ width: beside.length ? 60 : 100, columns: 1, itemIds: [ids[0]] }];
  if (beside.length) blocks.push({ width: 40, columns: beside.length > 2 ? 2 : 1, itemIds: [...beside] });
  return { version: 0, rest: 'SHELVES', rows: [{ height: 'LARGE', blocks }] };
}

/** What the page shows: the saved layout (or the default one) for the items there are, in the shop's order, and the items left for the rest. */
export function arrange<T extends { id: string }>(saved: Layout | null | undefined, items: readonly T[]): { layout: Layout; rest: T[] } {
  const ids = items.map((i) => i.id);
  const layout = tidy(saved ?? defaultLayout(ids), new Set(ids));
  const placed = new Set(layout.rows.flatMap((r) => r.blocks.flatMap((b) => b.itemIds)));
  return { layout, rest: items.filter((i) => !placed.has(i.id)) };
}
