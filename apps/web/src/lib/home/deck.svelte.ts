// The cyex deck installer the front page links: the pinned one at first (deck-release.ts, the newest
// when this was written), then what our own server last read from GitHub's release list. So a release
// made after the last deploy is picked up, and a visitor's browser never asks GitHub. Nothing moves the
// link to an older release, and any failure leaves it where it was.
import { PINNED, newer, releaseFrom, type DeckRelease } from './deck-release';
import { settled } from './settle';

export const deck = $state<DeckRelease>({ ...PINNED });

let started = false;

export async function refreshDeck(): Promise<void> {
  if (typeof window === 'undefined' || started) return;
  started = true;
  await settled(3000);
  try {
    const res = await fetch('/download/deck.json', { signal: AbortSignal.timeout(12000) });
    const got = res.ok ? releaseFrom(await res.json()) : null;
    if (got && !newer(deck.version, got.version)) Object.assign(deck, got);
  } catch {
    // Offline: the pinned installer stays.
  }
}
