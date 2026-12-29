// The report queue as the admin reads it: reports grouped per emote (or per profile picture, ADR
// 0054), how old, and which row to pick once one is resolved.
import { count, date, iso } from '$lib/format';

export type Reported = { id: string; createdAt: string; kind?: 'EMOTE' | 'PICTURE' | 'OFFLINE_SCREEN'; emote?: { id: string } | null; sameFile?: readonly FileMate[]; picture?: { picture: { id: string } } | null; offlineScreen?: { id: string } | null };
export type ReportGroup<R extends Reported> = { key: string; emote: R['emote']; picture: R['picture']; screen: R['offlineScreen']; reports: R[] };

/**
 * One group per emote, picture or offline screen (a deleted emote's or a gone picture's reports each stand
 * alone), the one with most reports first. A picture's key starts `pic-` and a
 * screen's `screen-`, so they never meet an emote's.
 */
export function groupReports<R extends Reported>(items: readonly R[]): ReportGroup<R>[] {
  const by = new Map<string, ReportGroup<R>>();
  for (const r of items) {
    const key = r.emote?.id ?? (r.picture ? `pic-${r.picture.picture.id}` : r.offlineScreen ? `screen-${r.offlineScreen.id}` : `gone-${r.id}`);
    const g: ReportGroup<R> = by.get(key) ?? { key, emote: r.emote, picture: r.picture, screen: r.offlineScreen, reports: [] };
    g.reports.push(r);
    by.set(key, g);
  }
  return [...by.values()].sort((a, b) => b.reports.length - a.reports.length);
}

/** Whether a group is about a profile picture (also a picture that is gone: its reports say so). */
export const isPictureGroup = (g: { reports: readonly { kind?: string }[] }) => g.reports[0]?.kind === 'PICTURE';

/** Whether a group is about an offline screen (also one that is gone). */
export const isScreenGroup = (g: { reports: readonly { kind?: string }[] }) => g.reports[0]?.kind === 'OFFLINE_SCREEN';

/** The most recent report of a group. */
export function newestReport<R extends Reported>(reports: readonly R[]): R | undefined {
  let best: R | undefined;
  for (const r of reports) if (!best || Date.parse(r.createdAt) > Date.parse(best.createdAt)) best = r;
  return best;
}

/** How long ago: `now`, `5m`, `3h`, `2d`, then the date after two weeks. */
export function age(iso: string, now: number): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return '';
  const s = Math.max(0, Math.floor((now - t) / 1000));
  if (s < 60) return 'now';
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  if (s < 14 * 86400) return `${Math.floor(s / 86400)}d`;
  return date(iso);
}

/** The key to pick after the group at `at` is gone: the one that took its place, else the last, else none. */
export function nextKey(keys: readonly string[], at: number): string | null {
  if (!keys.length) return null;
  return keys[Math.min(Math.max(at, 0), keys.length - 1)];
}

/** Another account's emote made from the reported one's file (`sameFile`); the API lists at most 50. */
export type FileMate = { id: string; name: string; state: string; deleted: boolean; owner?: { id: string; displayName: string } | null };
export const FILE_MATES_MAX = 50;

/** Whose emotes a takedown takes along, for its dialog; empty when the file is only in the reported emote. */
export function takesAlong(mates: readonly FileMate[]): string {
  const n = mates.length;
  if (!n) return '';
  const owners = [...new Map(mates.flatMap((m) => (m.owner ? [[m.owner.id, iso(m.owner.displayName)] as const] : []))).values()];
  const names = owners.length > 3 ? [...owners.slice(0, 3), `${count(owners.length - 3)} more`] : owners;
  const who = names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}` : (names[0] ?? '');
  const what = n === 1 ? '1 emote of another account' : `${count(n)}${n >= FILE_MATES_MAX ? ' or more' : ''} emotes of other accounts`;
  return `Also takes down ${what} made from the same file${who ? ` (${who})` : ''}.`;
}

export type Sized = { files: { name: string; format?: string; scale: number; width: number; height: number; isStatic: boolean }[] };

/** One animated-or-plain WebP file per scale, smallest first (the still files and other formats left out). */
export function sizesOf<E extends Sized>(e: E): E['files'] {
  const seen = new Set<number>();
  return e.files
    .filter((f) => !f.isStatic && f.name.endsWith('.webp') && !seen.has(f.scale) && !!seen.add(f.scale))
    .sort((a, b) => a.scale - b.scale);
}

/** The emote's flags as words, for a flag row (animated, zero width, wide, private). */
export function flagWords(e: { animated: boolean; flags: { zeroWidth: boolean; private: boolean; wide: boolean } }): string[] {
  const out: string[] = [];
  if (e.animated) out.push('Animated');
  if (e.flags.zeroWidth) out.push('Zero-width');
  if (e.flags.wide) out.push('Wide');
  if (e.flags.private) out.push('Private');
  return out;
}

/** A picture's flags as words, for the flag row of a picture report. */
export function pictureWords(p: { current: boolean; blocked: boolean; picture: { animated: boolean } }): string[] {
  const out: string[] = [];
  if (p.picture.animated) out.push('Animated');
  out.push(p.current ? 'Current picture' : 'Switched away');
  if (p.blocked) out.push('File blocked');
  return out;
}
