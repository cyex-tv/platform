// The widths as menu entries, for phones, where the blocks stand under each other without a divider.
import type { IconName } from '$lib/components/Icon.svelte';
import { blockAt, equalWidths, nudge, type Board, type Thing } from './board';
import type { Editor } from './editor.svelte';

export type Extra = { label: string; icon: IconName; run: () => void };

/** Wider, narrower and equal, each only when it changes something. */
export function widthEntries(ed: Editor, block: string, what: Thing): Extra[] {
  const s = blockAt(ed.now, block);
  if (!s) return [];
  const row = ed.now.rows[s.row].key;
  const entry = (label: string, icon: IconName, next: Board): Extra[] => {
    const widths = next.rows.find((r) => r.key === row)?.blocks.map((b) => b.width).join(' / ');
    return next === ed.now ? [] : [{ label, icon, run: () => void ed.apply(next, { focus: what, say: `The row is ${widths} now.` }) }];
  };
  return [...entry('Wider', 'plus', nudge(ed.now, block, 10)), ...entry('Narrower', 'minus', nudge(ed.now, block, -10)), ...entry('Equal widths', 'wide', equalWidths(ed.now, row))];
}
