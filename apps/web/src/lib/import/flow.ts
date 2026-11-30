// The emote import's pure rules (ADR 0043), so they are unit tested: when the sign-up prompt
// shows and what it says, which platforms the flow offers, the steps (one per chosen platform,
// skip one, skip the rest, jump between them), what each platform sends and the summary's words.
import { ApiError } from '$lib/api';
import { count } from '$lib/format';
import type { ApprovalState, ImportPreviewQuery, ImportProvider, ImportSourcesQuery } from '$lib/gql/graphql';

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

/** The prompt shows once (not dismissed yet), and only when there is something to import. */
export function shouldPrompt(seen: boolean, sources: readonly Source[]): boolean {
  return !seen && offered(sources).length > 0;
}

/** "We found 57 emotes you uploaded on 7TV and 12 on FFZ." */
export function promptText(sources: readonly Source[]): string {
  const list = offered(sources);
  if (!list.length) return '';
  const [first, ...rest] = list;
  const parts = [`${emotes(first.importable)} you uploaded on ${first.name}`, ...rest.map((s) => `${count(s.importable)} on ${s.name}`)];
  return `We found ${listJoin(parts)}.`;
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

// ---- The steps.

export type StepStatus = 'todo' | 'done' | 'skipped';
export type Plan = {
  /** The chosen platforms, in the order they are gone through. */
  order: Provider[];
  status: Partial<Record<Provider, StepStatus>>;
  /** The platform shown, or the summary. */
  at: Provider | 'summary';
};

export function startPlan(chosen: readonly Provider[]): Plan {
  const order = [...new Set(chosen)];
  return { order, status: Object.fromEntries(order.map((p) => [p, 'todo'])), at: order[0] ?? 'summary' };
}

/** The first platform after `from` still to do, else the summary. */
function after(plan: Plan, from: Provider, status: Plan['status']): Provider | 'summary' {
  const i = plan.order.indexOf(from);
  return plan.order.slice(i + 1).find((p) => status[p] === 'todo') ?? plan.order.find((p) => status[p] === 'todo') ?? 'summary';
}

/** Next: this platform is done, on to the next one still to do (or the summary). */
export function next(plan: Plan): Plan {
  if (plan.at === 'summary') return plan;
  const status = { ...plan.status, [plan.at]: 'done' as const };
  return { ...plan, status, at: after(plan, plan.at, status) };
}

/** Skip this platform: nothing comes from it, on to the next one. */
export function skip(plan: Plan): Plan {
  if (plan.at === 'summary') return plan;
  const status = { ...plan.status, [plan.at]: 'skipped' as const };
  return { ...plan, status, at: after(plan, plan.at, status) };
}

/** Skip all: this one and every platform not looked at yet are skipped; to the summary. */
export function skipAll(plan: Plan): Plan {
  const status = { ...plan.status };
  for (const p of plan.order) if (p === plan.at || status[p] === 'todo') status[p] = 'skipped';
  return { ...plan, status, at: 'summary' };
}

/** Bring a skipped platform back (its tab, or the summary's link) and show it. */
export function include(plan: Plan, p: Provider): Plan {
  if (!plan.order.includes(p)) return plan;
  return { ...plan, status: { ...plan.status, [p]: plan.status[p] === 'skipped' ? 'todo' : plan.status[p] }, at: p };
}

/** A tab: show that platform (or the summary), whatever its state. */
export function jump(plan: Plan, to: Provider | 'summary'): Plan {
  if (to !== 'summary' && !plan.order.includes(to)) return plan;
  return { ...plan, at: to };
}

/** The platforms that will send something (not skipped). */
export const kept = (plan: Plan) => plan.order.filter((p) => plan.status[p] !== 'skipped');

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
