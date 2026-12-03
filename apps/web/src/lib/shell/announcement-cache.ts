// The server's memory of the live announcement, so a page doesn't wait on the API for it. A
// fresh answer is reused; a stale one is handed out at once while one request refreshes it in
// the background. Only the very first read (or one after a failure with nothing kept) waits,
// and only up to `wait`. The announcement is the same for everyone: the closed list stays per device.
import type { Announcement } from './announcement.svelte';

/** How long an answer counts as fresh. A new or removed announcement shows within this. */
export const ANNOUNCE_FRESH_MS = 15_000;
/** After a failed ask, the next one comes this soon. */
const RETRY_MS = 5_000;

export type AnnouncementReader = () => Promise<Announcement | null>;

/** A reader of the announcement that asks `ask` at most once per `fresh`, never making a page wait longer than `wait`. */
export function cachedAnnouncement(ask: () => Promise<Announcement | null>, wait: number, fresh = ANNOUNCE_FRESH_MS, now = Date.now): AnnouncementReader {
  let value: Announcement | null | undefined;
  let askedAt = -Infinity;
  let flight: Promise<void> | null = null;

  const refresh = (): Promise<void> => {
    flight ??= ask()
      .then(
        (a) => {
          value = a;
          askedAt = now();
        },
        () => {
          // Keep what we had; try again soon.
          askedAt = now() - fresh + RETRY_MS;
        },
      )
      .finally(() => {
        flight = null;
      });
    return flight;
  };

  return async () => {
    if (value !== undefined && now() - askedAt < fresh) return value;
    const asking = refresh();
    if (value !== undefined) return value;
    await Promise.race([asking, new Promise<void>((done) => setTimeout(done, wait))]);
    return value ?? null;
  };
}
