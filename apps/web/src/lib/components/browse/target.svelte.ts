// The sets the browse page adds to: yours and those you edit with EMOTES (never a global one).
// One of them is the target ("Adding to"): it starts as your channel's active set, and a pick is
// remembered on this device. The list comes without emotes (someone may have hundreds of full sets):
// those of the chosen set are read when it is chosen, those of the sets your channels show right after
// it (`activeIds`, a tile's "active" mark), another's when something goes into it, once each (`load`),
// and `marks` reads the names in all of them for the tile menu's list of sets. A set whose emotes are
// here knows which it holds (`held`, so a tile can show a tick and a menu Add or Remove) and its slots
// (`items`, by name, for the tray and the counts: one emote can be in a set several times under
// different names, each a slot). It adds and removes one slot with the same mutations the set page uses.
//
// `put` and `take` are what the page's controls call (the tile's +, its menu, a drop on the rail,
// the tray): they refuse a full set before asking the API, say what happened in a toast with Undo,
// and work on one emote or many (a selection), one request after another like the selection bar.
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { ApiError, gql } from '$lib/api';
import type { Picture } from '$lib/emote';
import { isUlid } from '$lib/ids';
import { clean } from '$lib/format';
import { grantOn } from '$lib/tool/editors';
import { notify } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import { ADD_SET_EMOTE, MY_CHANNELS, MY_SET_MEMBERS, MY_SETS, REMOVE_SET_EMOTE } from '$lib/queries';
import { isNameClash, openNames } from '$lib/sets/names.svelte';
import { readSet } from '$lib/sets/whole';

/** An emote as the tray shows it: `id` is the emote's, `name` its name in the set (the slot). */
export type SetItem = Picture & { id: string; name: string };

export type TargetSet = {
  id: string;
  name: string;
  /** CHANNEL or PERSONAL (the set menu offers "Set active" on channel sets only). Left out by older callers. */
  kind?: string;
  capacity: number;
  /** How many slots it uses as the API counted them; `used()` is the number now. */
  slotsUsed: number;
  /** What is here of its emotes: names and ids with their pictures (`all`), without (`names`), or nothing yet. */
  here?: 'names' | 'all';
  /** Its emotes couldn't be read. */
  failed?: boolean;
  /** Ids of the emotes it holds (in one slot or more). */
  held: SvelteSet<string>;
  /** Its slots' names: one per name, so the size is what counts against the capacity. */
  slots: SvelteSet<string>;
  /** Its slots by name with their pictures, oldest first (the tray lists them newest first). */
  items: SvelteMap<string, SetItem>;
  /** A channel shows it (LIVE). */
  active: boolean;
  /** Whose set it is: yours (`mine`) or an account you edit for; the rail groups by it. */
  ownerId: string;
  ownerName: string;
  mine: boolean;
  /** The channels of its owner, so the filter finds a set by channel. */
  channels: string[];
};

const KEY = 'cyex.browse.target';

function remembered(): string {
  try {
    return localStorage.getItem(KEY) ?? '';
  } catch {
    return '';
  }
}

function forget() {
  try {
    localStorage.removeItem(KEY);
  } catch {
    /* nothing to forget */
  }
}

/** `Main` for your set, `nora_byte · Main` for one you edit for: what toasts and menus call it. */
export function setLabel(s: Pick<TargetSet, 'name' | 'mine' | 'ownerName'>): string {
  return s.mine || !s.ownerName ? clean(s.name) : `${clean(s.ownerName)} · ${clean(s.name)}`;
}

/** How many slots a set uses. */
export const used = (s: Pick<TargetSet, 'slots' | 'slotsUsed' | 'here'>) => (s.here ? s.slots.size : s.slotsUsed);

/** Room left in a set (each slot takes one, so an emote under two names takes two). */
export const free = (s: Pick<TargetSet, 'capacity' | 'slots' | 'slotsUsed' | 'here'>) => Math.max(0, s.capacity - used(s));

/** Puts what was read of a set into it, in place of what was there. */
function fill(s: TargetSet, items: readonly SetItem[], here: 'names' | 'all') {
  s.held.clear();
  s.slots.clear();
  s.items.clear();
  for (const i of items) {
    s.held.add(i.id);
    s.slots.add(i.name);
    s.items.set(i.name, i);
  }
  s.here = here;
}

/**
 * Follows a change made elsewhere (the set editor) that has no picture with it: the counts and the
 * "In set" marks move at once; the tray gets the slot's picture on the next read.
 */
export function followSlot(
  s: TargetSet,
  change: { kind: 'add' | 'remove'; id: string; name: string; stillIn?: boolean } | { kind: 'rename'; id: string; from: string; to: string },
) {
  if (!s.here) {
    if (change.kind !== 'rename') s.slotsUsed += change.kind === 'add' ? 1 : -1;
    return;
  }
  if (change.kind === 'rename') {
    const item = s.items.get(change.from);
    s.slots.delete(change.from);
    s.items.delete(change.from);
    s.slots.add(change.to);
    if (item) s.items.set(change.to, { ...item, name: change.to });
  } else if (change.kind === 'add') {
    s.slots.add(change.name);
    s.held.add(change.id);
  } else {
    s.slots.delete(change.name);
    s.items.delete(change.name);
    if (!change.stillIn) s.held.delete(change.id);
  }
}

/** The names an emote has in a set, oldest first. */
export const slotsOf = (s: Pick<TargetSet, 'items'>, emoteId: string): string[] => [...s.items.values()].filter((i) => i.id === emoteId).map((i) => i.name);

class Target {
  sets = $state<TargetSet[] | null>(null);
  error = $state('');
  chosenId = $state('');
  #loading: Promise<void> | null = null;
  /** The sets being read now, by id. */
  #reads = new Map<string, Promise<void>>();
  #marks: Promise<void> | null = null;
  #for = '';
  /** Ends the reads of the account that was here. */
  #left = new AbortController();

  /** The emotes in the sets your own channels show right now (`#readShown` reads them): what a tile's "active" mark follows. */
  activeIds = $derived.by(() => {
    const out = new Set<string>();
    for (const s of this.sets ?? []) if (s.active && s.mine) for (const id of s.held) out.add(id);
    return out;
  });

  get current(): TargetSet | undefined {
    return this.sets?.find((s) => s.id === this.chosenId);
  }

  byId(id: string): TargetSet | undefined {
    return this.sets?.find((s) => s.id === id);
  }

  /** A set's new name, so the rail shows it without a reload. */
  rename(id: string, name: string) {
    const s = this.byId(id);
    if (s) s.name = name;
  }

  /** Loads once per page view (again after `refresh`); signed out, there is nothing to load. */
  ensure() {
    const me = session.me?.id ?? '';
    if (me !== this.#for) {
      // Signed out or someone else: forget the last account's sets.
      this.#for = me;
      this.sets = null;
      this.chosenId = '';
      this.#left.abort();
      this.#left = new AbortController();
      this.#reads.clear();
      this.#marks = null;
    }
    if (!me || this.sets || this.#loading) return;
    void this.refresh();
  }

  refresh(): Promise<void> {
    this.error = '';
    this.#loading = (async () => {
      try {
        const [r, ch] = await Promise.all([gql(MY_SETS, {}), gql(MY_CHANNELS, {})]);
        const me = session.me?.id;
        const active = new Set(ch.myChannels.map((c) => c.activeSetId).filter(Boolean) as string[]);
        const writable = [...r.mySets, ...r.editorSets.filter((s) => grantOn(r.editorOf, s.owner?.id, me).has('EMOTES'))].filter(
          (s) => s.kind !== 'GLOBAL',
        );
        const byId = new Map(writable.map((s) => [s.id, s]));
        const own = new Set(r.mySets.map((s) => s.id));
        const myLogins = [...new Set(ch.myChannels.filter((c) => !c.account || c.account.id === me).map((c) => c.login))];
        const loginsOf = (owner: string) => [...new Set(ch.myChannels.filter((c) => c.account?.id === owner).map((c) => c.login))];
        const sets: TargetSet[] = [...byId.values()].map((s) => {
          const mine = own.has(s.id);
          return {
            id: s.id,
            name: s.name,
            kind: s.kind,
            capacity: s.capacity,
            slotsUsed: s.slotsUsed,
            held: new SvelteSet<string>(),
            slots: new SvelteSet<string>(),
            items: new SvelteMap<string, SetItem>(),
            active: active.has(s.id),
            ownerId: s.owner?.id ?? '',
            ownerName: s.owner?.displayName ?? '',
            mine,
            channels: mine ? myLogins : loginsOf(s.owner?.id ?? ''),
          };
        });
        const ids = sets.map((s) => s.id);
        if (!ids.includes(this.chosenId)) {
          const saved = remembered();
          // A set remembered by its old ULID is none of these now (sets are Snowflakes): forget it.
          if (saved && !ids.includes(saved) && isUlid(saved)) forget();
          this.chosenId = ids.includes(saved) ? saved : (sets.find((s) => s.active && s.mine)?.id ?? sets.find((s) => s.active)?.id ?? ids[0] ?? '');
        }
        // The chosen set and the active ones show what they did until they are read again; the others are read when something needs them.
        for (const s of sets) {
          const was = this.byId(s.id);
          if (was && (s.id === this.chosenId || (s.active && s.mine))) Object.assign(s, { held: was.held, slots: was.slots, items: was.items, here: was.here });
        }
        this.#reads.clear();
        this.#marks = null;
        this.sets = sets;
        void this.#readShown();
      } catch (e) {
        this.error = e instanceof Error ? e.message : 'Couldn’t load your sets.';
      } finally {
        this.#loading = null;
      }
    })();
    return this.#loading;
  }

  /** Reads all of a set's emotes, with their pictures (a very big one in pages): once, until `refresh` (again when that failed). */
  load(set: TargetSet): Promise<void> {
    return set.here === 'all' && !set.failed ? Promise.resolve() : this.#read(set);
  }

  /** Reads the chosen set, then the others your channels show (`activeIds`), one after another: the API gives an account few whole sets at once. */
  async #readShown() {
    const first = this.current;
    const shown = (this.sets ?? []).filter((s) => s.active && s.mine && s.id !== first?.id);
    for (const s of first ? [first, ...shown] : shown) {
      // Refreshed or signed out meanwhile: the newer list reads its own.
      if (this.byId(s.id) !== s) return;
      await this.#read(s).catch(() => {});
    }
  }

  #read(set: TargetSet): Promise<void> {
    const running = this.#reads.get(set.id);
    if (running) return running;
    set.failed = false;
    /** The set as it is listed now: a refresh meanwhile made a new one. */
    const now = () => this.byId(set.id) ?? set;
    const p = readSet(set.id, { signal: this.#left.signal })
      .then((got) => {
        if (!got) throw new ApiError('That set isn’t there any more.', 'not_found');
        const members = [...got.emotes].sort((a, b) => (a.addedAt ?? '').localeCompare(b.addedAt ?? ''));
        fill(now(), members.map((m) => ({ id: m.emote.id, name: m.name || m.emote.name, host: m.emote.host, animated: m.emote.animated, files: m.emote.files })), 'all');
      })
      .catch((e: unknown) => {
        now().failed = true;
        throw e;
      })
      .finally(() => {
        if (this.#reads.get(set.id) === p) this.#reads.delete(set.id);
      });
    this.#reads.set(set.id, p);
    return p;
  }

  /** The set with what it holds, read first when that isn't here; null (and a toast) when it can't be read. */
  async #open(set: TargetSet): Promise<TargetSet | null> {
    try {
      await this.load(set);
      return this.byId(set.id) ?? set;
    } catch (e) {
      notify(e instanceof Error && e.message ? e.message : `Couldn’t load ${setLabel(set)}. Try again.`, true);
      return null;
    }
  }

  /**
   * The names and ids in every set, so the tile menu's list of sets can mark the ones that hold an emote. No field of
   * the API says that for one emote, so it is asked for only when that list opens, once until `refresh`.
   */
  marks(): Promise<void> {
    this.#marks ??= gql(MY_SET_MEMBERS, {})
      .then((r) => {
        for (const s of [...r.mySets, ...r.editorSets]) {
          const set = this.byId(s.id);
          // One that was read whole knows more (and what was just added to it).
          if (set && !set.here) fill(set, s.emotes.map((m) => ({ id: m.emote.id, name: m.name, host: '', animated: false, files: [] })), 'names');
        }
      })
      .catch((e: unknown) => {
        this.#marks = null;
        throw e;
      });
    return this.#marks;
  }

  choose(id: string) {
    this.chosenId = id;
    // One that can't be read says so where its emotes go (the tray), with Try again.
    if (this.current) void this.load(this.current).catch(() => {});
    try {
      localStorage.setItem(KEY, id);
    } catch {
      /* not remembered */
    }
  }

  /**
   * Adds one emote to a set (the chosen one by default), under `name` or its own name; returns the
   * name it went in under. Throws the API's error.
   */
  async add(emoteId: string, set = this.current, item?: SetItem, name?: string): Promise<string> {
    if (!set) return '';
    const r = await gql(ADD_SET_EMOTE, name ? { setId: set.id, emoteId, input: { name } } : { setId: set.id, emoteId });
    // The name it went in under: the API's answer, else what was asked (its own name for a quick add).
    const as = r.addSetEmote?.name || name || item?.name || '';
    set.held.add(emoteId);
    set.slots.add(as);
    if (item) set.items.set(as, { ...item, id: emoteId, name: as });
    return as;
  }

  /** Takes one slot (by its name in the set) out of a set. */
  async removeSlot(set: TargetSet, name: string) {
    const item = set.items.get(name);
    if (!item) return;
    await gql(REMOVE_SET_EMOTE, { setId: set.id, emoteId: item.id, name });
    set.items.delete(name);
    set.slots.delete(name);
    if (!slotsOf(set, item.id).length) set.held.delete(item.id);
  }

  /** Takes every slot of one emote out of a set. */
  async remove(emoteId: string, set = this.current) {
    if (!set) return;
    for (const name of slotsOf(set, emoteId)) await this.removeSlot(set, name);
  }

  /**
   * "Names in <set>" for one emote: every name it has there, and more. `owner` is the uploader's
   * name; `start` fills the add field (a quick add that clashed). The set here follows each change.
   */
  names(set: TargetSet, item: SetItem, owner?: string | null, start?: string, next?: () => void, onadded?: (id: string) => void) {
    openNames({
      set: { id: set.id, label: setLabel(set) },
      emote: { id: item.id, name: item.name, owner, picture: item },
      start,
      next,
      onchange: (c) => {
        followSlot(set, c);
        if (c.kind !== 'add') return;
        if (set.here) set.items.set(c.name, { ...item, name: c.name });
        onadded?.(item.id);
      },
    });
  }

  review(set: TargetSet, items: SetItem[], onadded?: (id: string) => void) {
    const [first, ...rest] = items;
    if (!first) return;
    const next = rest.length ? () => this.review(set, rest, onadded) : undefined;
    this.names(set, first, null, first.name, next, onadded);
  }

  /**
   * Adds emotes to `set` and says so in a toast with Undo. A full set is refused before anything
   * is sent; what doesn't fit is left out and counted. Returns the ids that went in.
   */
  async put(into: TargetSet, emotes: readonly SetItem[]): Promise<string[]> {
    const set = into.here ? into : await this.#open(into);
    if (!set) return [];
    const label = setLabel(set);
    const fresh = emotes.filter((e) => !set.held.has(e.id));
    if (!fresh.length) {
      if (emotes.length === 1) {
        const e = emotes[0];
        const as = slotsOf(set, e.id);
        const where = as.length === 1 && as[0] !== e.name ? ` as ${clean(as[0])}` : '';
        notify(`${clean(e.name)} is already in ${label}${where}.`, false, { ms: 6000, action: { label: 'Names…', run: () => this.names(set, e) } });
      } else notify(`All selected emotes are already in ${label}.`);
      return [];
    }
    const room = free(set);
    const clashes = fresh.filter((e) => set.slots.has(e.name));
    const available = fresh.filter((e) => !set.slots.has(e.name));
    if (room === 0 && !clashes.length) {
      notify(`${label} is full (${used(set)}/${set.capacity}). Remove an emote first.`, true);
      return [];
    }
    /** The slots that went in, by name (for Undo). */
    const added: string[] = [];
    let taken = clashes.length;
    let failed = 0;
    let overflow = Math.max(0, available.length - room);
    let message = '';
    const going = available.slice(0, room);
    for (const [i, e] of going.entries()) {
      try {
        added.push(await this.add(e.id, set, e));
      } catch (err) {
        const code = err instanceof ApiError ? err.code : '';
        if (code === 'set_full') {
          overflow += 1;
          break;
        }
        if (isNameClash(err)) {
          taken += 1;
          clashes.push(e);
        } else {
          message = err instanceof Error ? err.message : '';
          // At the limit on set edits the rest would be refused too.
          failed += code === 'rate_limited' ? going.length - i : 1;
          if (code === 'rate_limited') break;
        }
      }
    }
    const one = fresh.length === 1 ? clean(fresh[0].name) : '';
    let text: string;
    if (added.length) text = one ? `Added ${one} to ${label}.` : `Added ${added.length} to ${label}.`;
    else if (taken && one) text = `${label} already has an emote called ${one}.`;
    else if (overflow && !added.length) text = `${label} is full.`;
    else text = one ? message || `Couldn’t add ${one}.` : `Nothing was added to ${label}.`;
    const extra = [
      !one && taken ? `${taken} ${taken === 1 ? 'has a name' : 'have names'} already used in this set.` : '',
      overflow && added.length ? `${overflow} didn’t fit because the set is full.` : '',
      !one && failed ? `${failed} couldn’t be added.${message ? ` ${message}` : ''}` : '',
    ].filter(Boolean);
    const all = [text, ...extra].join(' ');
    if (added.length) {
      const originals = added.map((name) => set.items.get(name)?.id);
      notify(all, false, { ms: 6000, action: { label: 'Undo', run: () => void this.#undoAdd(set, added.filter((name, i) => set.items.get(name)?.id === originals[i])) } });
    } else if (!clashes.length || failed || overflow) notify(all, true);
    this.review(set, clashes);
    return added.map((name) => set.items.get(name)?.id ?? '').filter(Boolean);
  }

  /** Takes emotes out of `set` (every slot of each), with Undo in the toast. Returns the ids taken out. */
  async take(from: TargetSet, ids: readonly string[]): Promise<string[]> {
    const set = from.here ? from : await this.#open(from);
    if (!set) return [];
    const names = ids.flatMap((id) => slotsOf(set, id));
    const gone = await this.takeSlots(set, names);
    const left = new Set([...set.items.values()].map((i) => i.id));
    return ids.filter((id) => !left.has(id) && gone.some((g) => g.id === id));
  }

  /** Takes slots (by name) out of `set`, with Undo in the toast. Returns the slots taken out. */
  async takeSlots(from: TargetSet, names: readonly string[]): Promise<SetItem[]> {
    const set = from.here ? from : await this.#open(from);
    if (!set) return [];
    const label = setLabel(set);
    const back = names.map((n) => set.items.get(n)).filter(Boolean) as SetItem[];
    const name = back.length === 1 ? clean(back[0].name) : '';
    const out: SetItem[] = [];
    let failed = '';
    for (const item of back) {
      try {
        await this.removeSlot(set, item.name);
        out.push(item);
      } catch (err) {
        failed = err instanceof Error ? err.message : 'Couldn’t remove the emote. Try again.';
        if (err instanceof ApiError && err.code === 'rate_limited') break;
      }
    }
    if (out.length) {
      const text = name ? `Removed ${name} from ${label}.` : `Removed ${out.length} from ${label}.`;
      notify(text, false, { ms: 6000, action: { label: 'Undo', run: () => void this.#undoTake(set, out) } });
    }
    if (failed) notify(back.length > 1 ? `${back.length - out.length} couldn’t be removed. ${failed}` : failed, true);
    return out;
  }

  async #undoAdd(set: TargetSet, names: string[]) {
    try {
      for (const name of names) await this.removeSlot(set, name);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Couldn’t undo that.', true);
    }
  }

  async #undoTake(set: TargetSet, items: SetItem[]) {
    try {
      for (const e of items) await this.add(e.id, set, e, e.name);
    } catch (e) {
      notify(e instanceof Error ? e.message : 'Couldn’t undo that.', true);
    }
  }
}

export const target = new Target();
