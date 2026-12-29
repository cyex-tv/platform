// Reading a whole set, however big. A set may hold 10.000 emotes (staff: more), and one answer of the
// API fits about 2.500 of them. So PUBLIC_SET asks for the emotes only up to `WHOLE_SET_SLOTS`: a
// normal set still takes one request, and a bigger one comes without its emotes (`isCut`). `wholeSet`
// reads those in pages then, a few at a time, and hands over what is there so far as it goes.
//
// What was read stays here with its version, for the last two big sets: opening one again, or reading
// it after a change, asks only for what changed since. Two readers of one set (its page and the list of
// sets you add to) share one read.
import { untrack } from 'svelte';
import { ApiError, CANCELLED, fetchWith, gql } from '$lib/api';
import type { PublicSetQuery } from '$lib/gql/graphql';
import { PUBLIC_SET, SET_CHANGES, SET_EMOTES } from '$lib/queries';
import { session } from '$lib/tool/session.svelte';
import { count } from '$lib/format';

type PublicSet = NonNullable<PublicSetQuery['set']>;
export type SetMember = PublicSet['emotes'][number];
type Known = { version: number; emotes: SetMember[] };

/** The most slots a set may use for its emotes to come with it. */
export const WHOLE_SET_SLOTS = 2000;
/** Emotes to a page: the most the API gives. */
export const SET_PAGE = 200;
/** Pages asked for at once. */
export const PAGES_AT_ONCE = 4;
/** How often a set that loses emotes while it is read is read again from the start. */
const ROUNDS = 3;
/** The wait before a failed page is asked for again; longer when the API is busy or says slow down. */
const WAIT_MS = 1000;
const LONG_WAIT_MS = 5000;
const KEEP = 2;

export type ReadOptions = {
  /** Stops the read: it rejects with code `aborted`. */
  signal?: AbortSignal;
  /** The emotes there so far, oldest first; each call has all of the one before and more after them. */
  onpart?: (emotes: SetMember[]) => void;
};

/** PUBLIC_SET's variables. */
export const publicSet = (id: string) => ({ id, emotesUpTo: WHOLE_SET_SLOTS });

/** Whether a set takes more than one answer. */
export const isBig = (set: { slotsUsed: number }) => set.slotsUsed > WHOLE_SET_SLOTS;

/** Whether a set came without its emotes because it has too many. */
export const isCut = (set: { slotsUsed: number; emotes: readonly unknown[] }) => isBig(set) && !set.emotes.length;

/** The quiet line while the rest of a set is on its way. The number that changes comes last, so nothing moves. */
export function restLine(loaded: number, total: number, doing: 'load' | 'search' | 'sort', failed = false): string {
  if (failed) return `Only ${count(loaded)} of ${count(total)} ${doing === 'search' ? 'searched' : 'loaded'}.`;
  const what = doing === 'search' ? `Searching all ${count(total)} emotes.` : doing === 'sort' ? `Sorts once all ${count(total)} are here.` : `Loading all ${count(total)} emotes.`;
  return `${what} So far: ${count(loaded)}`;
}

type Run = {
  version: number;
  ctl: AbortController;
  users: number;
  parts: Set<(emotes: SetMember[]) => void>;
  soFar: SetMember[];
  done: Promise<Known>;
};
const kept = new Map<string, Known>();
const reading = new Map<string, Run>();
let viewer: string | null = null;

/** What an account may see of a set is its own: signing in as someone else, or out, forgets what was read. */
function sameViewer() {
  untrack(() => {
    if (!session.known) return;
    const me = session.me?.id ?? '';
    if (viewer !== null && viewer !== me) {
      kept.clear();
      reading.clear();
    }
    viewer = me;
  });
}

/** A set with all its emotes, or null when there is none. */
export async function readSet(id: string, options: ReadOptions = {}): Promise<PublicSet | null> {
  const { set } = await gql(PUBLIC_SET, publicSet(id), options.signal ? fetchWith(options.signal) : undefined);
  return set ? wholeSet(set, options) : null;
}

/** `set` with all its emotes: as it is when they came with it, else read now. */
export async function wholeSet(set: PublicSet, options: ReadOptions = {}): Promise<PublicSet> {
  if (!isCut(set)) return set;
  sameViewer();
  let known: Known | null = kept.get(set.id) ?? null;
  if (known && known.version < set.version) known = await catchUp(set.id, known, options.signal);
  known ??= await join(set, options);
  return { ...set, emotes: known.emotes };
}

function keep(id: string, known: Known) {
  kept.delete(id);
  kept.set(id, known);
  for (const old of kept.keys()) if (kept.size > KEEP) kept.delete(old);
}

/** What was read before with the changes since; null when the API can't say them, so all of it is read again. */
async function catchUp(id: string, known: Known, signal?: AbortSignal): Promise<Known | null> {
  let changes;
  try {
    changes = (await gql(SET_CHANGES, { id, since: known.version }, signal ? fetchWith(signal) : undefined)).setChanges;
  } catch {
    if (signal?.aborted) throw new ApiError(CANCELLED, 'aborted');
  }
  if (!changes || changes.full) return null;
  const slots = new Map(known.emotes.map((m) => [m.name, m]));
  for (const name of changes.removedNames) slots.delete(name);
  for (const m of [...changes.added, ...changes.renamed, ...changes.updated]) slots.set(m.name, m);
  const at = (m: SetMember) => (m.addedAt ? Date.parse(m.addedAt) : 0);
  const now = { version: changes.version, emotes: [...slots.values()].sort((a, b) => at(a) - at(b)) };
  if (kept.get(id) === known) keep(id, now);
  return now;
}

/** Reads the pages of `set`, or joins whoever reads them already. The last one to leave stops it. */
function join(set: PublicSet, { signal, onpart }: ReadOptions): Promise<Known> {
  if (signal?.aborted) return Promise.reject(new ApiError(CANCELLED, 'aborted'));
  const on = reading.get(set.id);
  const run = on && on.version >= set.version ? on : start(set);
  run.users += 1;
  if (onpart) {
    run.parts.add(onpart);
    if (run.soFar.length) onpart(run.soFar);
  }
  return new Promise((resolve, reject) => {
    const leave = () => {
      if (onpart) run.parts.delete(onpart);
      run.users -= 1;
      if (!run.users) {
        if (reading.get(set.id) === run) reading.delete(set.id);
        run.ctl.abort();
      }
      reject(new ApiError(CANCELLED, 'aborted'));
    };
    signal?.addEventListener('abort', leave, { once: true });
    run.done.then(resolve, reject).finally(() => signal?.removeEventListener('abort', leave));
  });
}

function start(set: PublicSet): Run {
  const run = { version: set.version, ctl: new AbortController(), users: 0, parts: new Set(), soFar: [] } as unknown as Run;
  reading.set(set.id, run);
  run.done = pages(set.id, run.ctl.signal, (emotes) => {
    // Read again from the start, it has less for a while: nobody goes back to that.
    if (emotes.length <= run.soFar.length) return;
    run.soFar = emotes;
    for (const tell of run.parts) tell(emotes);
  })
    .then((emotes) => {
      const known = { version: set.version, emotes };
      if (reading.get(set.id) === run) keep(set.id, known);
      return known;
    })
    .finally(() => {
      // The pages still on their way when one failed.
      run.ctl.abort();
      if (reading.get(set.id) === run) reading.delete(set.id);
    });
  return run;
}

/** Every page of a set, in order, each name once. */
async function pages(id: string, signal: AbortSignal, onpart: (emotes: SetMember[]) => void): Promise<SetMember[]> {
  const ask = (page: number) => twice(async () => (await gql(SET_EMOTES, { id, page, perPage: SET_PAGE }, fetchWith(signal))).setEmotes, signal);
  for (let round = 0; round < ROUNDS; round++) {
    const got: SetMember[][] = [];
    const names = new Set<string>();
    const emotes: SetMember[] = [];
    let ready = 0;
    let shrunk = false;
    const first = await ask(1);
    // A set that was deleted meanwhile answers as an empty one.
    if (!first.total) throw new ApiError('That set isn’t there any more.', 'not_found');
    const take = (page: number, answer: typeof first) => {
      if (signal.aborted) return;
      // An emote taken out moves the ones after it a place forward, so one may have slipped between two pages.
      if (answer.total < first.total) shrunk = true;
      got[page] = answer.items;
      const before = emotes.length;
      while (got[ready + 1]) {
        for (const m of got[++ready]) {
          if (names.has(m.name)) continue;
          names.add(m.name);
          emotes.push(m);
        }
      }
      if (emotes.length > before) onpart([...emotes]);
    };
    take(1, first);
    const last = Math.ceil(first.total / SET_PAGE);
    let next = 2;
    await Promise.all(
      Array.from({ length: PAGES_AT_ONCE }, async () => {
        while (next <= last && !shrunk && !signal.aborted) {
          const page = next++;
          take(page, await ask(page));
        }
      }),
    );
    if (signal.aborted) throw new ApiError(CANCELLED, 'aborted');
    if (!shrunk && emotes.length >= first.total) return emotes;
  }
  throw new ApiError('This set is being changed right now. Try again in a moment.', 'busy');
}

/** Asks once more after a wait when it fails. */
export async function twice<T>(ask: () => Promise<T>, signal: AbortSignal): Promise<T> {
  try {
    return await ask();
  } catch (e) {
    if (signal.aborted) throw e;
    const slow = e instanceof ApiError && (e.code === 'rate_limited' || e.code === 'busy');
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, slow ? LONG_WAIT_MS : WAIT_MS);
      signal.addEventListener('abort', () => (clearTimeout(timer), resolve()), { once: true });
    });
    if (signal.aborted) throw e;
    return ask();
  }
}
