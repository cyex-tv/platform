// Who shows which badge and paint, loaded once and shared by every name on the page.
//   - The catalog (`cosmetics`, public: every badge and paint) is asked for once per visit. The
//     admin pages ask for it signed in (`loadCatalog({ unreleased: true })`), which no cache keeps,
//     so a badge or paint just made is there at once, also one nobody holds or can buy yet.
//   - Chatters by platform id (`userCosmetics`) are batched: every lookup made in the same tick
//     goes out as one request of up to 100 ids, and each id is asked for once (no N+1).
//   - Anyone's account by id (`accountCosmetics`, public): `wantLooks(ids)` batches like chatters
//     and fills the same `looks`, so a name anywhere (profile, editors, search, activity) is drawn
//     in its paint from one cache, each account asked for once.
//   - An account's own selection (`myCosmetics`: yours, or one you edit with PROFILE) lives in
//     `looks`, a reactive map by account id, so the account menu and the profile change together
//     when a badge or paint is picked.
//   - Staff can change a badge or paint at any time (its look, its picture: a new picture is a new
//     file address). An open tab asks for the catalog again when it comes back into view after a
//     minute, and every 5 minutes while in view (refreshCosmetics), and swaps each badge and paint
//     it shows for its current version by id, so nobody keeps an old version until a reload.
import { gql, gqlPublic } from '$lib/api';
import type { BadgeFieldsFragment, CosmeticsQuery, MyCosmeticsQuery, PaintFieldsFragment, Platform } from '$lib/gql/graphql';
import { ACCOUNT_COSMETICS, BADGE_SITE_NAMES, COSMETICS, MY_COSMETICS, USER_COSMETICS } from '$lib/queries';
import { batches, mergeLooks, toAsk } from './merge';
import { setSiteNames } from './site-name.svelte';

/**
 * A badge. One of cyex deck's (ADR 0064) isn't in the CDN's size ladder: its pictures come as ready
 * addresses per size (`sized`; `moving` the animated ones), and `files` is empty.
 */
export type SizedPicture = { size: number; url: string };
export type Badge = Omit<BadgeFieldsFragment, 'image'> & { image: BadgeFieldsFragment['image'] & { sized?: readonly SizedPicture[]; moving?: readonly SizedPicture[] } };
export type Paint = PaintFieldsFragment;
/**
 * What a name shows: badge, paint, name font (an ID of the catalog's `fonts`) and, for an account,
 * its role colour (`nameColor`, null for none; absent when not known).
 */
export type Look = { badge: Badge | null; paint: Paint | null; fontId?: string | null; nameColor?: string | null };
export type Owned = MyCosmeticsQuery['myCosmetics'];
export type NameFont = CosmeticsQuery['cosmetics']['fonts'][number];
export type Catalog = { badges: Map<string, Badge>; paints: Map<string, Paint>; fonts: NameFont[] };

export const NO_LOOK: Look = { badge: null, paint: null };

let catalogAsk: Promise<Catalog> | null = null;
let staffAsk: Promise<Catalog> | null = null;
// Set once the catalog is dropped (staff edited it, or a refresh): the next ask checks with the API
// instead of taking the browser's 30 s copy of the last answer.
let recheck = false;
const revalidate: typeof fetch = (input, init) => fetch(input, { ...init, cache: 'no-cache' });

const toCatalog = ({ cosmetics }: CosmeticsQuery): Catalog => ({
  badges: new Map(cosmetics.badges.map((b) => [b.id, b])),
  paints: new Map(cosmetics.paints.map((p) => [p.id, p])),
  fonts: cosmetics.fonts ?? [],
});

/**
 * Every badge and paint, by id. A failed request isn't kept, so the next call tries again.
 * `unreleased`: for the admin pages, the same list past every cache, so new unreleased ones show.
 */
export function loadCatalog(opts: { unreleased?: boolean } = {}): Promise<Catalog> {
  if (opts.unreleased) {
    if (staffAsk) return staffAsk;
    const mine = gql(COSMETICS, {}, fetch).then(toCatalog);
    staffAsk = mine;
    mine.catch(() => {
      if (staffAsk === mine) staffAsk = null;
    });
    return mine;
  }
  if (catalogAsk) return catalogAsk;
  // The same for everyone, so it goes as a cacheable GET.
  const mine = gqlPublic(COSMETICS, {}, recheck ? revalidate : fetch).then(toCatalog);
  catalogAsk = mine;
  recheck = false;
  mine.catch(() => {
    if (catalogAsk === mine) catalogAsk = null;
  });
  return mine;
}

/**
 * Asks what our own pages call the badges (ADR 0109). `now` (after staff changed one): past every
 * cache. Never throws: when it fails, the names there are stay.
 */
export async function loadSiteNames(now = false): Promise<void> {
  try {
    setSiteNames((await (now ? gql(BADGE_SITE_NAMES, {}) : gqlPublic(BADGE_SITE_NAMES, {}))).badgeSiteNames);
  } catch {
    // Next time.
  }
}

/** Forget the catalog (after staff change a badge or paint). */
export function forgetCatalog() {
  catalogAsk = null;
  staffAsk = null;
  recheck = true;
}

/** A look with its badge and paint swapped for their versions in `c` (gone ones drop to none). */
export function freshLook(l: Look, c: Catalog): Look {
  const badge = l.badge ? (c.badges.get(l.badge.id) ?? null) : null;
  const paint = l.paint ? (c.paints.get(l.paint.id) ?? null) : null;
  return badge === l.badge && paint === l.paint ? l : { ...l, badge, paint };
}

let catalogAt = 0;
let refreshing: Promise<void> | null = null;

/**
 * Asks for the catalog again and puts the current version of every badge and paint into what the
 * page shows: the looks by account and the cached owned lists. One request at a time.
 */
export function refreshCosmetics(): Promise<void> {
  if (refreshing) return refreshing;
  catalogAsk = null;
  recheck = true;
  void loadSiteNames();
  const run = loadCatalog()
    .then((c) => {
      catalogAt = Date.now();
      for (const [id, l] of Object.entries(looks)) {
        const next = freshLook(l, c);
        if (next !== l) looks[id] = next;
      }
      for (const [id, ask] of ownedAsk)
        ownedAsk.set(
          id,
          ask.then((o) => ({
            ...o,
            badges: o.badges.map((b) => c.badges.get(b.id) ?? b),
            paints: o.paints.map((p) => c.paints.get(p.id) ?? p),
          })),
        );
    })
    .catch(() => {})
    .finally(() => {
      refreshing = null;
    });
  refreshing = run;
  return run;
}

/** Keeps the page's badges and paints current while it's open; returns the undo (root layout). */
export function keepCosmeticsFresh(): () => void {
  const STALE = 60_000;
  const EVERY = 5 * 60_000;
  catalogAt ||= Date.now();
  void loadSiteNames();
  const due = () => !document.hidden && Date.now() - catalogAt >= STALE && void refreshCosmetics();
  document.addEventListener('visibilitychange', due);
  const timer = setInterval(() => !document.hidden && void refreshCosmetics(), EVERY);
  return () => {
    document.removeEventListener('visibilitychange', due);
    clearInterval(timer);
  };
}

// ---- Chatters by platform id, batched -------------------------------------------------------

const MAX_IDS = 100;
const byChatter = new Map<string, Promise<Look>>();
const queued = new Map<Platform, Map<string, (l: Look) => void>>();
let flushing = false;

function flush() {
  flushing = false;
  const batches = [...queued.entries()];
  queued.clear();
  for (const [platform, waiting] of batches) {
    const ids = [...waiting.keys()];
    for (let i = 0; i < ids.length; i += MAX_IDS) {
      const chunk = ids.slice(i, i + MAX_IDS);
      Promise.all([gqlPublic(USER_COSMETICS, { platform, userIds: chunk }), loadCatalog()])
        .then(([{ userCosmetics }, cat]) => {
          const found = new Map(userCosmetics.map((u) => [u.platformUserId, u]));
          for (const id of chunk) {
            const u = found.get(id);
            waiting.get(id)!({
              badge: (u?.badgeId && cat.badges.get(u.badgeId)) || null,
              paint: (u?.paintId && cat.paints.get(u.paintId)) || null,
              fontId: u?.fontId ?? null,
            });
          }
        })
        .catch(() => {
          // Names still show, just plain; a later page can ask again.
          for (const id of chunk) {
            byChatter.delete(`${platform}:${id}`);
            waiting.get(id)!(NO_LOOK);
          }
        });
    }
  }
}

/** What a Twitch or Kick user shows. Lookups made in the same tick share one request. */
export function lookFor(platform: Platform, platformUserId: string): Promise<Look> {
  const key = `${platform}:${platformUserId}`;
  const known = byChatter.get(key);
  if (known) return known;
  const p = new Promise<Look>((resolve) => {
    let list = queued.get(platform);
    if (!list) queued.set(platform, (list = new Map()));
    list.set(platformUserId, resolve);
  });
  byChatter.set(key, p);
  if (!flushing) {
    flushing = true;
    queueMicrotask(flush);
  }
  return p;
}

// ---- Accounts you may see the cosmetics of (yours, or edited with PROFILE) -----------------

/** The look of accounts whose cosmetics this browser loaded, by account id. Reactive. */
export const looks = $state<Record<string, Look>>({});

const ownedAsk = new Map<string, Promise<Owned>>();
/** Accounts whose look is known or being asked for (so each is asked once). */
const askedAccounts = new Set<string>();
let accountQueue = new Set<string>();
let accountsFlushing = false;

function flushAccounts() {
  accountsFlushing = false;
  const ids = [...accountQueue];
  accountQueue = new Set();
  for (const chunk of batches(ids)) {
    gql(ACCOUNT_COSMETICS, { accountIds: chunk })
      .then(({ accountCosmetics }) => {
        // An account's own selection (loadOwned) is newer than this answer.
        // Only its role colour is taken from here.
        const known = mergeLooks(chunk, accountCosmetics, new Set(chunk.filter((id) => ownedAsk.has(id))), looks);
        for (const [id, l] of Object.entries(known)) looks[id] = l;
      })
      .catch(() => {
        // Names still show, just plain; a later page can ask again.
        for (const id of chunk) askedAccounts.delete(id);
      });
  }
}

/** Ask for what these accounts show; their `looks` fill in. Lookups in the same tick share one request. */
export function wantLooks(ids: readonly (string | null | undefined)[]) {
  const fresh = toAsk(ids, askedAccounts);
  if (!fresh.length) return;
  for (const id of fresh) {
    askedAccounts.add(id);
    accountQueue.add(id);
  }
  if (!accountsFlushing) {
    accountsFlushing = true;
    queueMicrotask(flushAccounts);
  }
}

/** Ask again for every look known here (after a role's colour changed); each stays as it is until the answer is in. */
export function refreshNameColors() {
  askedAccounts.clear();
  wantLooks(Object.keys(looks));
}

/** A look the page already has (loaded with it): shared like any other, and not asked for again. */
export function seedLook(accountId: string, look: Look) {
  if (askedAccounts.has(accountId) && looks[accountId]) return;
  looks[accountId] = { ...look, nameColor: look.nameColor ?? looks[accountId]?.nameColor };
  // A seed without the role colour still asks the API, for that colour.
  if (look.nameColor === undefined) wantLooks([accountId]);
  else askedAccounts.add(accountId);
}

function lookOf(o: Pick<Owned, 'badges' | 'paints' | 'badgeId' | 'paintId' | 'fontId'>): Look {
  return {
    badge: o.badges.find((b) => b.id === o.badgeId) ?? null,
    paint: o.paints.find((p) => p.id === o.paintId) ?? null,
    fontId: o.fontId ?? null,
  };
}

/**
 * What an account owns and shows. `mine` asks for yours (no accountId); otherwise for an account
 * you edit with PROFILE. Shared per account; `fresh` asks again.
 */
export function loadOwned(accountId: string, mine: boolean, fresh = false): Promise<Owned> {
  const known = ownedAsk.get(accountId);
  if (known && !fresh) return known;
  const p = gql(MY_COSMETICS, { accountId: mine ? null : accountId }).then(({ myCosmetics }) => {
    looks[accountId] = { ...lookOf(myCosmetics), nameColor: looks[accountId]?.nameColor };
    // The role colour isn't in myCosmetics: asked for by id like anyone's (its badge and paint kept).
    wantLooks([accountId]);
    return myCosmetics;
  });
  ownedAsk.set(accountId, p);
  p.catch(() => {
    if (ownedAsk.get(accountId) === p) ownedAsk.delete(accountId);
  });
  return p;
}

/** After a pick: the new look everywhere, and the cached answer updated in place. */
export function picked(accountId: string, owned: Owned, pick: Partial<Pick<Owned, 'badgeId' | 'paintId' | 'fontId'>>): Owned {
  const next = { ...owned, ...pick };
  looks[accountId] = { ...lookOf(next), nameColor: looks[accountId]?.nameColor };
  ownedAsk.set(accountId, Promise.resolve(next));
  return next;
}

/** Forget everything account-bound (signing out). */
export function forgetLooks() {
  ownedAsk.clear();
  askedAccounts.clear();
  for (const k of Object.keys(looks)) delete looks[k];
}
