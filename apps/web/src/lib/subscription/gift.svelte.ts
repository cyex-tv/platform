// Gifting a subscription: ask for a Polar checkout, open it over the page, then ask `mySentGifts`
// until the webhook has marked the gift PAID. Whether a gift was paid is never decided here.
//
//   idle → starting → paying → confirming → done
//        ↘ idle with an error      ↘ idle (closed without paying)   ↘ slow (still waiting; it keeps checking)
//                                   ↘ failed (expired, mismatch, undeliverable, refunded)
import { ApiError, gql } from '$lib/api';
import { MY_SENT_GIFTS, START_GIFT_CHECKOUT, type GiftKind, type SentGift } from '$lib/queries';
import { openPayment, type PolarEvent } from '$lib/shop/polar';
import { safeCheckoutUrl } from '$lib/shop/shop';
import { recipientLogin } from '$lib/shown-login';
import { unreachableMessage } from '$lib/components/problem';
import { notify } from '$lib/tool/notices.svelte';
import { stillMe } from '$lib/tool/same-account';
import { giftDays, giftEndText, giftMessage } from './hub';

export type GiftPhase = 'idle' | 'starting' | 'paying' | 'confirming' | 'slow' | 'done' | 'failed';
export type GiftTarget = { id: string; displayName: string; platform?: string; login?: string };

export const gift = $state<{
  phase: GiftPhase;
  error: string | null;
  /** The recipient and length of the gift being paid for (or just paid for). */
  to: GiftTarget | null;
  kind: GiftKind;
  /** The paid gift, once seen. */
  paid: SentGift | null;
}>({ phase: 'idle', error: null, to: null, kind: 'MONTH', paid: null });

const POLL_MS = 2500;
const SLOW_MS = 90_000;
const GIVE_UP_MS = 10 * 60_000;
let timer: ReturnType<typeof setTimeout> | undefined;
let gen = 0;

const say = (e: unknown) =>
  e instanceof ApiError ? (e.code === 'offline' || e.code === 'timeout' ? unreachableMessage() : giftMessage(e.code, e.message)) : 'Couldn’t reach the server. Nothing was charged. Try again in a moment.';

function stop() {
  clearTimeout(timer);
  timer = undefined;
}

/** The gift being waited for: by id once the checkout answered, else by the checkout address' id. */
type Want = { giftId?: string | null; checkoutId?: string | null };
const matches = (g: SentGift, w: Want) => (w.giftId ? g.id === w.giftId : !!w.checkoutId && g.checkoutId === w.checkoutId);

function finish(g: SentGift) {
  gift.paid = g;
  gift.kind = g.kind;
  if (g.recipient) gift.to = { id: g.recipient.id, displayName: g.recipient.displayName };
  gift.phase = 'done';
  notify(`Gift paid. ${gift.to?.displayName ?? 'They'} get${gift.to ? 's' : ''} ${giftDays(g.kind)} days.`);
}

async function check(w: Want): Promise<'paid' | 'failed' | 'waiting'> {
  try {
    const list = (await gql(MY_SENT_GIFTS, { limit: 20 })).mySentGifts;
    const g = list.find((x) => matches(x, w));
    if (!g) return 'waiting';
    if (g.status === 'PAID') {
      finish(g);
      return 'paid';
    }
    const why = giftEndText(g.status);
    if (why) {
      gift.error = why;
      gift.phase = 'failed';
      return 'failed';
    }
  } catch {
    // Asked again on the next turn.
  }
  return 'waiting';
}

function poll(mine: number, w: Want, since: number) {
  stop();
  timer = setTimeout(async () => {
    if (mine !== gen) return;
    const r = await check(w);
    if (mine !== gen || r !== 'waiting') return;
    const waited = Date.now() - since;
    if (waited > GIVE_UP_MS) {
      gift.phase = 'idle';
      gift.error = 'Your gift will arrive once payment is confirmed. Refresh to check.';
      return;
    }
    if (waited > SLOW_MS && gift.phase === 'confirming') gift.phase = 'slow';
    poll(mine, w, since);
  }, POLL_MS);
}

/** Starts the checkout for a gift and opens Polar's window over the page. */
export async function startGift(to: GiftTarget, kind: GiftKind, anonymous: boolean): Promise<void> {
  if (gift.phase !== 'idle' && gift.phase !== 'failed' && gift.phase !== 'done') return;
  const mine = ++gen;
  stop();
  Object.assign(gift, { error: null, to, kind, paid: null, phase: 'starting' as GiftPhase });
  try {
    // Another account signed in meanwhile: the page is loading again.
    if (!(await stillMe())) return;
    const { startGiftCheckout: co } = await gql(START_GIFT_CHECKOUT, { recipientId: to.id, kind, anonymous, ...recipientLogin(to) });
    if (mine !== gen) return;
    const url = safeCheckoutUrl(co.checkoutUrl);
    if (!url) {
      gift.phase = 'idle';
      gift.error = 'Couldn’t open the payment page securely. Nothing was charged. Try again in a moment.';
      return;
    }
    const want: Want = { giftId: co.giftId, checkoutId: co.transactionId };
    gift.phase = 'paying';
    const onevent = (e: PolarEvent) => {
      if (mine !== gen) return;
      if (e.name === 'success') {
        gift.phase = 'confirming';
        poll(mine, want, Date.now());
      } else if (e.name === 'close' && gift.phase === 'paying') {
        gift.phase = 'idle';
        stop();
        // A payment can still land after the window was closed: look once more.
        void check(want);
      }
    };
    openPayment(url, onevent).catch(() => {
      // The hosted page only when the window never showed and nothing has settled meanwhile (the wait may already have seen the payment).
      if (mine === gen && gift.phase === 'paying') window.location.assign(url);
    });
    poll(mine, want, Date.now());
  } catch (e) {
    if (mine !== gen) return;
    gift.phase = 'idle';
    gift.error = say(e);
  }
}

/** Back from Polar's hosted page (`?gift=<checkout id>`): wait for that gift like after the overlay. */
export function watchGift(checkoutId: string) {
  if (gift.phase !== 'idle') return;
  const mine = ++gen;
  gift.error = null;
  gift.phase = 'confirming';
  poll(mine, { checkoutId }, Date.now());
}

/** Back to a clean slate: after the dialog is closed (or the page left). */
export function resetGift() {
  gen++;
  stop();
  Object.assign(gift, { phase: 'idle' as GiftPhase, error: null, to: null, kind: 'MONTH' as GiftKind, paid: null });
}

/** Whether a payment is in flight: closing the dialog then only hides it, the wait goes on. */
export const waiting = () => gift.phase === 'paying' || gift.phase === 'confirming' || gift.phase === 'slow' || gift.phase === 'starting';
