// For steps in the name of the account the site shows (allowing an app, redeeming a code, paying,
// claiming an offer). Every tab shares one session, so signing in as someone else in another tab
// leaves the wrong name on screen. While a page made for such a step is open it asks who is signed in
// each time the window gets focus or the tab comes back, and hears it from the account another tab
// keeps (`cyexMe`, the root layout's); a step anywhere else asks each time. When that is someone else
// the page loads again; nothing is sent before that.
import { ApiError, gql } from '$lib/api';
import { ME } from '$lib/queries';
import { session } from './session.svelte';

/** Loads the page again (on an object, so a test can watch it). */
export const again = { load: (): void => location.reload() };

type Page = {
  account: () => string | null | undefined;
  holding: () => boolean;
  /** It was the signed-in account when last asked, and the page stayed in front since. */
  sure: boolean;
  asking: Promise<boolean> | null;
};
let open: Page | null = null;
/** A step on a page that doesn't watch (the campaign pop-up opens on any): never sure. */
const anywhere: Page = { account: () => session.me?.id, holding: () => false, sure: false, asking: null };

function changed(p: Page): false {
  p.sure = false;
  if ((open === p || p === anywhere) && !p.holding()) again.load();
  return false;
}

function ask(p: Page): Promise<boolean> {
  const shown = p.account();
  if (!shown) return Promise.resolve(true);
  return (p.asking ??= gql(ME, {})
    .then(
      ({ me }) => {
        if (me.id !== shown) return changed(p);
        p.sure = p !== anywhere;
        return true;
      },
      (e: unknown) => {
        // Signed out altogether: the step itself hears that, and its page knows what to say.
        if (e instanceof ApiError && e.code === 'signed_out') return true;
        throw e;
      },
    )
    .finally(() => (p.asking = null)));
}

/**
 * Watches while the page is open; call it in an `$effect`, which ends it. `account` is the ID of the
 * account the page shows, null while it shows none. `holding`: something of that account is open
 * over the page (a payment window), so loading again waits for the first step after it is closed.
 * `justAsked`: the page asks who is signed in as it opens. Any other shows the account of the site's
 * first load, maybe from long before this page, so its first step asks.
 */
export function watchAccount(account: Page['account'], holding: Page['holding'] = () => false, justAsked = false): () => void {
  const p: Page = { account, holding, sure: justAsked, asking: null };
  open = p;
  const back = () => {
    if (document.visibilityState !== 'visible') return;
    p.sure = false;
    // One that fails is made again by the next step (`stillMe`).
    ask(p).catch(() => {});
  };
  const kept = (e: StorageEvent) => {
    const shown = account();
    if (e.key === 'cyexMe' && e.newValue && shown && e.newValue !== shown) changed(p);
  };
  addEventListener('focus', back);
  addEventListener('storage', kept);
  document.addEventListener('visibilitychange', back);
  return () => {
    removeEventListener('focus', back);
    removeEventListener('storage', kept);
    document.removeEventListener('visibilitychange', back);
    if (open === p) open = null;
  };
}

/**
 * Whether the account the page shows is still the signed-in one: awaited right before a step in its
 * name. False: the page is loading again, so nothing may be sent. Throws when it couldn't be asked.
 */
export async function stillMe(): Promise<boolean> {
  const p = open ?? anywhere;
  if (p.sure || !p.account()) return true;
  return ask(p);
}
