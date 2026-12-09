// Appearance → Pause animated emotes, per device (localStorage cyexPauseEmotes). While on, animated
// emotes show their still first frame and play while their tile is hovered or focused. Separate from
// reduced motion, which freezes them for good (EmotePicture).
import { PAUSE_EMOTES_KEY, readPauseEmotes } from '$lib/account/settings';

export const pauseEmotes = $state<{ on: boolean }>({ on: false });

/** Reads the saved choice (call once mounted). */
export function syncPauseEmotes() {
  try {
    pauseEmotes.on = readPauseEmotes(localStorage.getItem(PAUSE_EMOTES_KEY));
  } catch {}
}

export function setPauseEmotes(on: boolean) {
  pauseEmotes.on = on;
  try {
    if (on) localStorage.setItem(PAUSE_EMOTES_KEY, '1');
    else localStorage.removeItem(PAUSE_EMOTES_KEY);
  } catch {}
}
