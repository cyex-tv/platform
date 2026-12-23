// A page showing an emote whose files are still being made looks again by itself and swaps the
// picture in once they are there: every 2 s for the first minute, then every 10 s for ten more.
// A tab in the background waits and looks as soon as it is shown again.
import { gql } from '$lib/api';
import { failed, ready } from '$lib/emote';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import { EMOTE } from '$lib/queries';

export type Made = Pick<EmoteFieldsFragment, 'host' | 'files' | 'processing' | 'animated'>;
const FAST = 2000;
const SLOW = 10_000;
const FAST_TRIES = 30;
const TRIES = 90;

/** Still being made: no files yet, and the job hasn't given up. */
export const making = (e: Pick<EmoteFieldsFragment, 'host' | 'files' | 'processing'>) => !ready(e as EmoteFieldsFragment) && e.processing !== 'FAILED' && e.processing !== 'READY';

export class Processing {
  /** Longer than a minute. */
  slow = $state(false);
  /** Stopped looking (about eleven minutes). */
  gaveUp = $state(false);

  /** Looks until the emote is made (or failed), then hands over what it got. Returns the stop. */
  watch(id: string, done: (made: Made) => void): () => void {
    this.slow = false;
    this.gaveUp = false;
    let tries = 0;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async () => {
      if (stopped || document.hidden) return; // `visible` picks it up again
      tries += 1;
      try {
        const e = (await gql(EMOTE, { id })).emote;
        if (stopped) return;
        if (e && (ready(e) || failed(e))) {
          done({ host: e.host, files: e.files, processing: e.processing, animated: e.animated });
          return;
        }
      } catch {
        // The next look tries again.
      }
      if (stopped) return;
      this.slow = tries >= FAST_TRIES;
      if (tries >= TRIES) this.gaveUp = true;
      else next();
    };
    const next = () => {
      clearTimeout(timer);
      timer = setTimeout(look, tries >= FAST_TRIES ? SLOW : FAST);
    };
    const visible = () => {
      if (!document.hidden && !this.gaveUp) next();
    };
    document.addEventListener('visibilitychange', visible);
    next();
    return () => {
      stopped = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', visible);
    };
  }
}
