// The emote import's pure rules (ADR 0043), so they are unit tested: where the sign-up prompt may
// show, what looking for someone's emotes sends to whom, which platforms the flow offers, what each platform sends, the picker's
// filters (search, name clashes, animated, wide, private) and the summary's words.
import { ApiError } from '$lib/api';
import { count } from '$lib/format';
import type { ApprovalState, ImportPreviewQuery, ImportProvider, ImportSourcesQuery, Platform } from '$lib/gql/graphql';

export type Source = ImportSourcesQuery['importSources'][number];
export type Preview = ImportPreviewQuery['importPreview'];
export type PreviewEmote = Preview['emotes'][number];
export type Provider = ImportProvider;

/** "1 emote", "57 emotes". */
export const emotes = (n: number) => `${count(n)} ${n === 1 ? 'emote' : 'emotes'}`;

/** "a", "a and b", "a, b and c". */
export function listJoin(parts: readonly string[]): string {
  if (parts.length <= 1) return parts[0] ?? '';
  return `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`;
}

/** The platforms with something to bring in now, in the API's order. */
export const offered = (sources: readonly Source[]) => sources.filter((s) => s.available && s.importable > 0);

/** Where the prompt may open: not while someone is working (the admin and the /me task pages), signing in, letting an app in or redeeming a code. */
export const promptAllowedOn = (pathname: string) => !/^\/(admin|me|signin|authorize|activate|restore|redeem)(\/|$)/.test(pathname);

/**
 * What looking for your emotes tells the other platforms, for the question before the first lookup: BTTV and
 * FFZ know Twitch accounts only. Empty when you have neither Twitch nor Kick, so there is nobody to look for.
 */
export function lookupText(platforms: readonly Platform[]): string {
  const sent: string[] = [];
  if (platforms.includes('TWITCH')) sent.push('your Twitch user ID to 7TV, BTTV and FFZ');
  if (platforms.includes('KICK')) sent.push('your Kick user ID to 7TV');
  return sent.length ? `To look for them, cyex.tv sends ${listJoin(sent)}.` : '';
}

/** Why a platform isn't on offer, in one line: its own message, or what we know. */
export function whyNot(s: Source): string {
  if (!s.available) return s.message ?? `${s.name} can’t be used right now.`;
  if (s.alreadyImported > 0) return `Everything you uploaded on ${s.name} is here already (${emotes(s.alreadyImported)}).`;
  return `No emotes you uploaded on ${s.name} were found.`;
}

/** The import's error codes, as a title and a line; `retry` when trying again can help. */
export type Problem = { code: string; title: string; text: string; retry: boolean };
const TITLES: Record<string, { title: string; text: string; retry: boolean }> = {
  import_no_account: { title: 'No account found there', text: 'None of the accounts you signed in with has an account on this platform.', retry: false },
  import_not_linked: { title: 'Link Twitch first', text: 'This platform works with Twitch accounts. Link your Twitch account in Settings to import from it.', retry: false },
  import_unavailable: { title: 'Couldn’t reach it', text: 'The platform didn’t answer. Try again in a few minutes.', retry: true },
  import_running: { title: 'An import is still running', text: 'One import runs at a time. Wait until it finishes to start another.', retry: true },
  too_many: { title: 'Too many at once', text: 'One import takes up to 1.000 emotes. Import the rest after it.', retry: false },
};
export function problem(e: unknown): Problem {
  const code = e instanceof ApiError ? e.code : 'network';
  const known = TITLES[code];
  if (known) return { code, ...known, text: e instanceof ApiError && e.message ? e.message : known.text };
  return { code, title: 'Something went wrong', text: e instanceof Error && e.message ? e.message : 'Try again.', retry: true };
}

// ---- What each platform sends.

/** The emotes that can be picked at all (not imported before), in the preview's order. */
export const selectable = (list: readonly PreviewEmote[]) => list.filter((e) => !e.alreadyImported).map((e) => e.externalId);

/**
 * What Import all takes and Customize starts with: everything not imported yet that the API ticks.
 * Private emotes are always in (they come in private), whatever an older API said about them.
 */
export const defaults = (list: readonly PreviewEmote[]) => list.filter((e) => (e.checked || e.private) && !e.alreadyImported).map((e) => e.externalId);

export type Choice = { mode: 'all' | 'custom'; ids: readonly string[] };

/** The ids a platform sends: Import all takes the defaults; Customize what is picked (in preview order), both up to `max`. */
export function sending(list: readonly PreviewEmote[], choice: Choice, max: number): string[] {
  if (choice.mode === 'all') return defaults(list).slice(0, max);
  const picked = new Set(choice.ids);
  return selectable(list).filter((id) => picked.has(id)).slice(0, max);
}

export type Tally = {
  total: number;
  listed: Record<ApprovalState, number>;
  personal: Record<ApprovalState, number>;
  private: number;
};

const zero = (): Record<ApprovalState, number> => ({ APPROVED: 0, PENDING: 0, DENIED: 0 });

/** Several platforms' tallies added up, for the selection summary. */
export function addTallies(list: readonly Tally[]): Tally {
  const t: Tally = { total: 0, listed: zero(), personal: zero(), private: 0 };
  for (const x of list) {
    t.total += x.total;
    t.private += x.private;
    for (const k of Object.keys(t.listed) as ApprovalState[]) {
      t.listed[k] += x.listed[k];
      t.personal[k] += x.personal[k];
    }
  }
  return t;
}

/** How the sent emotes come in: listing and personal use here, private ones. */
export function tally(list: readonly PreviewEmote[], ids: readonly string[]): Tally {
  const want = new Set(ids);
  const t: Tally = { total: 0, listed: zero(), personal: zero(), private: 0 };
  for (const e of list) {
    if (!want.has(e.externalId)) continue;
    t.total += 1;
    t.listed[e.publicListing] += 1;
    t.personal[e.personalUse] += 1;
    if (e.private) t.private += 1;
  }
  return t;
}

/** The summary's lines for one platform. */
export function tallyLines(t: Tally): string[] {
  if (!t.total) return [];
  const parts = (r: Record<ApprovalState, number>, yes: string) =>
    [r.APPROVED && `${count(r.APPROVED)} ${yes}`, r.PENDING && `${count(r.PENDING)} waiting for review`, r.DENIED && `${count(r.DENIED)} denied`].filter(Boolean) as string[];
  const lines = [`Public listing: ${listJoin(parts(t.listed, 'listed right away'))}.`, `Personal use: ${listJoin(parts(t.personal, 'approved'))}.`];
  if (t.private) lines.push(`${t.private === 1 ? '1 comes' : `${count(t.private)} come`} in private, only for you.`);
  return lines;
}

/** An approval state in plain words, for the list. */
export const STATE_WORD: Record<ApprovalState, string> = { APPROVED: 'Approved', PENDING: 'Waiting for review', DENIED: 'Denied' };

/** "112 × 112 px", or that the platform didn't say. */
export const dims = (e: Pick<PreviewEmote, 'width' | 'height'>) => (e.width && e.height ? `${e.width} × ${e.height} px` : 'Size not given');

// ---- The picker's filters.

/** What the picker shows: every emote, the ones not here yet (the start), or one kind. */
export type Show = 'new' | 'all' | 'picked' | 'clash' | 'animated' | 'wide' | 'private';

/** At least twice as wide as tall (a personal emote can't be wider than 3:1). */
export const isWide = (e: Pick<PreviewEmote, 'width' | 'height'>) => !!(e.width && e.height && e.width >= e.height * 2);

const key = (name: string) => name.trim().toLowerCase();

/**
 * The names (lowercased) two or more of your emotes share, over every platform loaded, the ones
 * here already included: importing both gives two emotes of one name, and a set takes only one.
 */
export function clashNames(lists: readonly (readonly PreviewEmote[])[]): Set<string> {
  const seen = new Set<string>();
  const twice = new Set<string>();
  for (const list of lists) for (const e of list) {
    const k = key(e.name);
    if (seen.has(k)) twice.add(k);
    seen.add(k);
  }
  return twice;
}
export const clashes = (e: PreviewEmote, names: ReadonlySet<string>) => names.has(key(e.name));

/** Whether an emote shows under `show` and the search `q` (a part of its name, any case). */
export function shown(e: PreviewEmote, show: Show, picked: boolean, names: ReadonlySet<string>, q: string): boolean {
  if (q && !key(e.name).includes(key(q))) return false;
  switch (show) {
    case 'all': return true;
    case 'new': return !e.alreadyImported;
    case 'picked': return picked;
    case 'clash': return clashes(e, names);
    case 'animated': return !e.alreadyImported && e.animated;
    case 'wide': return !e.alreadyImported && isWide(e);
    case 'private': return !e.alreadyImported && e.private;
  }
}

/**
 * Keep one of each name: of the picked emotes whose name is taken (by one here already, or by an
 * earlier pick in platform order), the ids to unpick, per platform.
 */
export function extraNames(parts: readonly { provider: Provider; emotes: readonly PreviewEmote[]; ids: readonly string[] }[]): Partial<Record<Provider, string[]>> {
  const taken = new Set<string>();
  for (const p of parts) for (const e of p.emotes) if (e.alreadyImported) taken.add(key(e.name));
  const out: Partial<Record<Provider, string[]>> = {};
  for (const p of parts) {
    const picked = new Set(p.ids);
    for (const e of p.emotes) {
      if (e.alreadyImported || !picked.has(e.externalId)) continue;
      const k = key(e.name);
      if (taken.has(k)) (out[p.provider] ??= []).push(e.externalId);
      else taken.add(k);
    }
  }
  return out;
}

/** The done state's outcome words. */
export const OUTCOME_WORD = { IMPORTED: 'Imported', SKIPPED: 'Left out', FAILED: 'Failed' } as const;
