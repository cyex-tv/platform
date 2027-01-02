// Your favorite emotes: private to the account, shared with the browser extension. Keys are
// `provider:id`; the site only makes `cyextv:` ones. Loaded once per account. A change shows at
// once and is put back, with a notice, if it doesn't reach the account.
import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { ApiError, gql } from '$lib/api';
import { count } from '$lib/format';
import { changeFavoriteEmotes, myFavoriteEmotes } from '$lib/queries/favorites';
import { fail, notify } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';

export const favoriteKey = (emoteId: string) => `cyextv:${emoteId}`;

type Answer = { keys: string[]; version: number; limit: number };

/** Failures after which the change may have reached the account all the same. */
const UNSURE = new Set(['timeout', 'offline', 'bad_answer']);

class Favorites {
  #for = $state('');
  #saved = $state.raw<readonly string[]>([]);
  #limit = $state(1000);
  #loaded = $state(false);
  #failed = $state(false);
  /** Changes not yet answered: what each key should be, and which change said so last. */
  readonly #pending = new SvelteMap<string, { on: boolean; seq: number }>();
  #version = -1;
  #seq = 0;
  #account = 0;
  #loading: Promise<void> | null = null;
  /** One request at a time: changes land in the order pressed, and no read overtakes one. */
  #queue: Promise<unknown> = Promise.resolve();

  #keys = $derived.by(() => {
    const saved = new Set(this.#saved);
    const keys = this.#saved.filter((k) => this.#pending.get(k)?.on !== false);
    for (const [k, p] of this.#pending) if (p.on && !saved.has(k)) keys.push(k);
    return keys;
  });
  #set = $derived(new Set(this.#keys));

  get #mine() {
    return this.#for === (session.me?.id ?? '');
  }
  /** Every favorite in the order it was added, changes on their way included. */
  get keys(): readonly string[] {
    return this.#mine ? this.#keys : [];
  }
  get limit() {
    return this.#limit;
  }
  /** The list of the signed-in account has arrived. */
  get loaded() {
    return this.#mine && this.#loaded;
  }
  /** The list couldn't be read: `load()` tries again. */
  get failed() {
    return this.#mine && this.#failed;
  }
  has(key: string) {
    return this.#mine && this.#set.has(key);
  }

  /** Loads once per account; signed out, there is nothing. Safe to call from an effect. */
  ensure() {
    const me = session.me?.id ?? '';
    untrack(() => {
      if (me !== this.#for) this.#reset(me);
      if (me && !this.#loaded && !this.#loading) void this.load();
    });
  }

  load(): Promise<void> {
    const me = session.me?.id ?? '';
    if (me !== this.#for) this.#reset(me);
    if (!me) return Promise.resolve();
    if (!this.#loading) {
      const account = this.#account;
      this.#loading = this.#next(() => this.#read(account));
    }
    return this.#loading;
  }

  #next<T>(run: () => Promise<T>): Promise<T> {
    const done = this.#queue.then(run);
    this.#queue = done;
    return done;
  }

  /** Adds or removes one. False when it didn't happen; the notice is already shown. */
  set(key: string, on: boolean): Promise<boolean> {
    this.ensure();
    if (!this.#for) return Promise.resolve(false);
    const account = this.#account;
    const seq = ++this.#seq;
    this.#pending.set(key, { on, seq });
    return this.#next(() => this.#send(account, key, on, seq));
  }

  async #send(account: number, key: string, on: boolean, seq: number): Promise<boolean> {
    if (account !== this.#account) return false;
    // A later press on the same key is waiting: it says what counts.
    if (this.#pending.get(key)?.seq !== seq) return true;
    try {
      const r = await gql(changeFavoriteEmotes, on ? { add: [key] } : { remove: [key] });
      if (account !== this.#account) return false;
      this.#apply(key, on, r.changeFavoriteEmotes.version);
      return true;
    } catch (e) {
      if (account !== this.#account) return false;
      this.#say(e);
      if (e instanceof ApiError && UNSURE.has(e.code)) void this.load();
      return false;
    } finally {
      if (account === this.#account && this.#pending.get(key)?.seq === seq) this.#pending.delete(key);
    }
  }

  async #read(account: number) {
    if (account !== this.#account) return;
    this.#failed = false;
    try {
      const r = await gql(myFavoriteEmotes, {});
      if (account === this.#account) this.#take(r.myFavoriteEmotes);
    } catch {
      if (account === this.#account && !this.#loaded) this.#failed = true;
    } finally {
      if (account === this.#account) this.#loading = null;
    }
  }

  /** A change answers with the version alone: any other than expected means someone else changed the list too. */
  #apply(key: string, on: boolean, version: number) {
    const real = this.#saved.includes(key) !== on;
    const expected = this.#version + (real ? 1 : 0);
    if (real) this.#saved = on ? [...this.#saved, key] : this.#saved.filter((k) => k !== key);
    this.#version = version;
    if (!this.#loaded || version !== expected) void this.load();
  }

  #take(a: Answer) {
    this.#version = a.version;
    this.#saved = a.keys;
    this.#limit = a.limit;
    this.#loaded = true;
    this.#failed = false;
  }

  #say(e: unknown) {
    if (e instanceof ApiError && e.code === 'favorites_full') {
      notify(`You can have up to ${count(this.#limit)} favorites. Remove one to add another.`, true);
    } else fail(e);
  }

  #reset(me: string) {
    this.#account++;
    this.#for = me;
    this.#saved = [];
    this.#limit = 1000;
    this.#loaded = false;
    this.#failed = false;
    this.#version = -1;
    this.#loading = null;
    this.#queue = Promise.resolve();
    this.#pending.clear();
  }
}

export const favorites = new Favorites();
