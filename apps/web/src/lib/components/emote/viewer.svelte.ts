// Who is looking at an emote page, and their sets. One per page, shared by the header actions,
// the phone action bar and the review block. Only the browser asks (only it has the cookie).
import { ApiError, gql } from '$lib/api';
import type { MySetNamesQuery } from '$lib/gql/graphql';
import { PERSONAL_NOT_APPROVED } from './approvals';
import { ADD_SET_EMOTE, MY_CHANNELS, MY_SET_NAMES, REPORT_EMOTE } from '$lib/queries';
import { clean } from '$lib/format';
import type { Picture } from '$lib/emote';
import { isNameClash, openNames, slotProblem } from '$lib/sets/names.svelte';

export type ViewerSet = MySetNamesQuery['mySets'][number];

export class Viewer {
  /** `none`: cyex.tv couldn't be reached, so nothing is offered. */
  who = $state<'loading' | 'out' | 'in' | 'none'>('loading');
  sets = $state<ViewerSet[]>([]);
  /** Ids of the sets active on one of your own channels ("on your channel"). */
  live = $state<ReadonlySet<string>>(new Set());
  /** The set the emote was last added to, by id. */
  added = $state<string | null>(null);
  addError = $state<string | null>(null);
  adding = $state<string | null>(null);
  /** The set a quick add hit a name clash in: the picker offers "Add under another name". */
  clash = $state<string | null>(null);
  reported = $state(false);
  private started = false;

  constructor(readonly emoteId: string) {}

  /** Sets the emote can go in (not the global one), the ones on your channels first. */
  get own(): ViewerSet[] {
    const own = this.sets.filter((s) => s.kind !== 'GLOBAL');
    return [...own.filter((s) => this.live.has(s.id)), ...own.filter((s) => !this.live.has(s.id))];
  }

  has(set: ViewerSet): boolean {
    return set.emotes.some((m) => m.emote.id === this.emoteId);
  }

  /** The names this emote has in a set (it can be there several times under different names). */
  namesIn(set: ViewerSet): string[] {
    return set.emotes.filter((m) => m.emote.id === this.emoteId).map((m) => m.name);
  }

  async load() {
    if (this.started) return;
    this.started = true;
    try {
      // mySets itself answers signed_out when there is no session, so no separate ME call.
      const [names, channels] = await Promise.all([gql(MY_SET_NAMES, {}), gql(MY_CHANNELS, {}).catch(() => null)]);
      this.sets = names.mySets;
      // Which set each of your channels shows; a failure only drops the "on your channel" marks.
      this.live = new Set((channels?.myChannels ?? []).map((c) => c.activeSetId).filter((id): id is string => !!id));
      this.who = 'in';
    } catch (e) {
      // Signed out: offer sign-in. cyex.tv unreachable: offer nothing.
      this.who = e instanceof ApiError && e.code === 'signed_out' ? 'out' : 'none';
    }
  }

  async add(setId: string, ownName = '') {
    if (this.adding) return;
    this.adding = setId;
    this.addError = null;
    this.clash = null;
    try {
      const r = await gql(ADD_SET_EMOTE, { setId, emoteId: this.emoteId });
      this.#slot(setId, r.addSetEmote.name);
    } catch (e) {
      if (isNameClash(e)) this.clash = setId;
      this.addError =
        e instanceof ApiError && e.code === 'personal_use_not_approved'
          ? PERSONAL_NOT_APPROVED
          : isNameClash(e)
            ? slotProblem(e, clean(ownName))
            : e instanceof Error
              ? e.message
              : 'Couldn’t add the emote. Try again.';
    } finally {
      this.adding = null;
    }
  }

  /** "Names in <set>": every name the emote has in one of your sets, and more (also when it isn't in it yet). */
  names(setId: string, emote: { name: string; owner?: string | null; picture?: Picture | null }, start?: string) {
    const set = this.sets.find((s) => s.id === setId);
    if (!set) return;
    this.addError = null;
    this.clash = null;
    openNames({
      set: { id: setId, label: clean(set.name) },
      emote: { id: this.emoteId, ...emote },
      start,
      onchange: (c) => {
        const now = this.sets.find((s) => s.id === setId);
        if (!now) return;
        if (c.kind === 'add') this.#slot(setId, c.name);
        else if (c.kind === 'rename') now.emotes = now.emotes.map((m) => (m.name === c.from ? { ...m, name: c.to } : m));
        else {
          now.emotes = now.emotes.filter((m) => m.name !== c.name);
          if (this.added === setId && !this.has(now)) this.added = null;
        }
      },
    });
  }

  #slot(setId: string, name: string) {
    const set = this.sets.find((s) => s.id === setId);
    if (set) set.emotes.push({ name, emote: { id: this.emoteId } });
    this.added = setId;
  }

  /** Sends a report. Throws with a message to show when it fails. */
  async report(reason: string) {
    await gql(REPORT_EMOTE, { id: this.emoteId, reason });
    this.reported = true;
  }
}
