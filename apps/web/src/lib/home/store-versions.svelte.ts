// The extension versions the front page's menu shows: the pinned ones at first, then what our own
// server last read from the stores. A failure keeps what is shown.
import { settled } from './settle';
import { PINNED, versionsFrom, type Versions } from './stores';

export const versions = $state<Versions>({ ...PINNED });

let started = false;

export async function refreshVersions(): Promise<void> {
  if (typeof window === 'undefined' || started) return;
  started = true;
  await settled(3000);
  try {
    const res = await fetch('/extension/versions.json', { signal: AbortSignal.timeout(12000) });
    if (res.ok) Object.assign(versions, versionsFrom(await res.json(), versions));
  } catch {
    // Offline: the pinned versions stay.
  }
}
