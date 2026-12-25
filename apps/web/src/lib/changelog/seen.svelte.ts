// Whether this device has seen the newest changelog entry. Remembered per device (localStorage),
// like the theme: no account setting. Nothing stored counts as not seen, so a returning reader
// gets the dot once; opening /changelog (or its menu row) marks it seen. The newest entry's id comes
// from the root layout's data: importing the entries here would send the whole changelog with every page.

export const SEEN_KEY = 'cyex.changelog.seen';

function read(): string | null {
  try {
    return localStorage.getItem(SEEN_KEY);
  } catch {
    return null;
  }
}

class WhatsNew {
  /** False until the browser has read the device's answer (never on the server). */
  unseen = $state(false);

  #latest = '';

  /** Reads the stored answer; call from an effect (the browser only). */
  load(latest: string) {
    this.#latest = latest;
    this.unseen = read() !== latest;
  }

  markSeen(latest = this.#latest) {
    this.unseen = false;
    try {
      localStorage.setItem(SEEN_KEY, latest);
    } catch {
      /* not remembered: the dot comes back next visit */
    }
  }
}

export const whatsNew = new WhatsNew();
