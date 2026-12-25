// Pure helpers of the by-account cosmetics cache (store.svelte.ts), kept apart so they are tested.
import type { Look } from './store.svelte';

export const MAX_ACCOUNTS = 100;

type Row = { accountId: string; badge?: Look['badge']; paint?: Look['paint']; fontId?: string | null; nameColor?: string | null };

/** The ids still to ask for: not known yet, not already waiting, each once, in order. */
export function toAsk(ids: readonly (string | null | undefined)[], known: ReadonlySet<string>): string[] {
  const out = new Set<string>();
  for (const id of ids) if (id && !known.has(id)) out.add(id);
  return [...out];
}

/** Batches of at most 100 ids, the API's limit. */
export function batches<T>(ids: readonly T[], size = MAX_ACCOUNTS): T[][] {
  const out: T[][] = [];
  for (let i = 0; i < ids.length; i += size) out.push(ids.slice(i, i + size));
  return out;
}

/**
 * What was asked, as looks: every asked id gets one (an account the API sent nothing for, because it
 * shows nothing, gets an empty look so it is never asked again), with its role colour (`nameColor`,
 * null for none). Ids in `keep` keep the badge, paint and font they have in `current`: a look already known
 * from the account's own selection is newer than this answer. Only their name colour is taken.
 */
export function mergeLooks(
  asked: readonly string[],
  rows: readonly Row[],
  keep: ReadonlySet<string> = new Set(),
  current: Readonly<Record<string, Look | undefined>> = {},
): Record<string, Look> {
  const by = new Map(rows.map((r) => [r.accountId, r]));
  const out: Record<string, Look> = {};
  for (const id of asked) {
    const r = by.get(id);
    const nameColor = r?.nameColor ?? null;
    if (keep.has(id)) {
      const known = current[id];
      out[id] = { badge: known?.badge ?? null, paint: known?.paint ?? null, fontId: known?.fontId ?? null, nameColor };
    } else out[id] = { badge: r?.badge ?? null, paint: r?.paint ?? null, fontId: r?.fontId ?? null, nameColor };
  }
  return out;
}
