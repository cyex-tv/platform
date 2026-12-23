// Your offline screens (ADR 0093), kept outside the page: an upload keeps running while you look at
// something else on the site, and its progress is there when you come back. The server's part (checking,
// converting) is read by polling while the section is on screen: often at first, then less, not at
// all in a hidden tab, and never once nothing is in progress.
import { ApiError, gql, uploadOfflineScreen } from '$lib/api';
import type { MyOfflineScreensFieldsFragment } from '$lib/gql/graphql';
import { DELETE_OFFLINE_SCREEN, MY_OFFLINE_SCREENS, SET_OFFLINE_SCREEN, SET_OFFLINE_SCREEN_PLATFORMS } from '$lib/queries';
import { fail } from '$lib/tool/notices.svelte';
import { factsProblem, failureText, fileProblem, inProgress, probe, typeOf } from './check';

export type Mine = MyOfflineScreensFieldsFragment;
export type Screen = Mine['history'][number];

/** The file on its way from this browser: read, then sent (`share` of its bytes), then handed over. */
export type Sending = { step: 'reading' | 'sending' | 'finishing'; share: number; bytes: number; url: string; video: boolean };
/** Why the last file didn't work. `retry`: the same file may go again (the connection failed, not the file). */
export type Problem = { text: string; retry: File | null; id: string | null };

export const offline = $state<{
  mine: Mine | null;
  sending: Sending | null;
  problem: Problem | null;
  busy: string | null;
}>({ mine: null, sending: null, problem: null, busy: null });

/** What the server is working on, if anything. */
export const working = (mine: Mine | null): Screen | null => mine?.history.find(inProgress) ?? null;

/** Your finished screens, newest first and at most `most`; the one in use is always among them. */
export function finished(mine: Mine | null, most: number): Screen[] {
  if (!mine) return [];
  const list = mine.history.filter((s) => s.state === 'READY');
  const { current } = mine;
  if (!current || list.slice(0, most).some((s) => s.id === current.id)) return list.slice(0, most);
  return [...list.filter((s) => s.id !== current.id).slice(0, most - 1), current];
}

/** Takes a fresh answer; when what was being worked on has failed meanwhile, says why. */
function apply(next: Mine) {
  const before = working(offline.mine);
  offline.mine = next;
  const after = before && next.history.find((s) => s.id === before.id);
  if (after?.state === 'FAILED') offline.problem = { text: failureText(after), retry: null, id: after.id };
}

export async function loadOffline(): Promise<Mine> {
  const mine = (await gql(MY_OFFLINE_SCREENS, {})).myOfflineScreens;
  apply(mine);
  return mine;
}

const POLL_FIRST_MS = 1_500;
const POLL_MOST_MS = 10_000;

/** The wait before the next look: back to the shortest whenever something moved, longer each time nothing did. */
export const nextWait = (wait: number, moved: boolean): number => (moved ? POLL_FIRST_MS : Math.min(POLL_MOST_MS, Math.round(wait * 1.5)));

const stamp = () => {
  const w = working(offline.mine);
  return w ? `${w.id} ${w.state} ${w.progress}` : '';
};

/** Keeps `mine` current until the returned function is called. Call it once something is in progress. */
export function follow(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let wait = POLL_FIRST_MS;
  let over = false;
  const look = async () => {
    const was = stamp();
    try {
      await loadOffline();
    } catch {
      // A missed look is made up for by the next one.
    }
    if (over) return;
    wait = nextWait(wait, stamp() !== was);
    plan();
  };
  const plan = () => {
    clearTimeout(timer);
    if (!over && !document.hidden) timer = setTimeout(look, wait);
  };
  const onvisible = () => {
    clearTimeout(timer);
    if (document.hidden) return;
    wait = POLL_FIRST_MS;
    void look();
  };
  document.addEventListener('visibilitychange', onvisible);
  plan();
  return () => {
    over = true;
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', onvisible);
  };
}

let abort: AbortController | null = null;
let sendingId: string | null = null;

const warn = (e: BeforeUnloadEvent) => e.preventDefault();

/** The refusals in the site's own words; everything else as the API says it. */
function refusal(err: unknown, mine: Mine): string {
  if (!(err instanceof ApiError)) return 'Couldn’t upload that. Try again.';
  const texts: Record<string, string> = {
    subscription_required: 'Offline screens are for subscribers.',
    upload_in_progress: 'Another upload is still going. Wait for it, or cancel it first.',
    rate_limited: `You can upload ${mine.limits.uploadsPerDay} times in 24 hours. Try again later.`,
    offline_screens_off: 'Offline screens aren’t available right now.',
    upload_expired: 'The upload took too long. Try again.',
    upload_missing: 'The upload didn’t arrive. Try again.',
    size_mismatch: 'The upload arrived incomplete. Try again.',
  };
  return texts[err.code] ?? err.message;
}
/** Failures of the way there, not of the file: the same file may simply go again. */
const AGAIN = ['offline', 'timeout', 'stalled', 'bad_answer', 'upload_failed', 'upload_expired', 'upload_missing', 'size_mismatch'];

/** Checks `file` here, then uploads it. It becomes your offline screen once the server has converted it. */
export async function send(file: File): Promise<void> {
  const mine = offline.mine;
  if (!mine || offline.sending || working(mine)) return;
  offline.problem = null;
  const early = fileProblem(file, mine.limits);
  if (early) {
    offline.problem = { text: early, retry: null, id: null };
    return;
  }
  const type = typeOf(file)!;
  const url = URL.createObjectURL(file);
  const ctl = (abort = new AbortController());
  offline.sending = { step: 'reading', share: 0, bytes: file.size, url, video: type.startsWith('video/') };
  try {
    const refused = factsProblem(await probe(file, url), mine.limits);
    if (ctl.signal.aborted) return;
    if (refused) {
      offline.problem = { text: refused, retry: null, id: null };
      return;
    }
    offline.sending.step = 'sending';
    addEventListener('beforeunload', warn);
    await uploadOfflineScreen(
      file,
      type,
      (share) => {
        if (!offline.sending) return;
        offline.sending.share = share;
        if (share >= 1) offline.sending.step = 'finishing';
      },
      { signal: ctl.signal, onstart: (id) => (sendingId = id) },
    );
    sendingId = null;
    await loadOffline();
  } catch (err) {
    const code = err instanceof ApiError ? err.code : '';
    if (code !== 'aborted') offline.problem = { text: refusal(err, mine), retry: !code || AGAIN.includes(code) ? file : null, id: null };
    // An upload that was started holds the one place there is: let go of it.
    if (sendingId) await gql(DELETE_OFFLINE_SCREEN, { id: sendingId }).then((r) => apply(r.deleteOfflineScreen), () => {});
    else await loadOffline().catch(() => {});
  } finally {
    removeEventListener('beforeunload', warn);
    URL.revokeObjectURL(url);
    offline.sending = null;
    abort = null;
    sendingId = null;
  }
}

/** Stops what is in progress: the upload from here, or the server's work on it. */
export async function cancel(): Promise<void> {
  if (offline.sending) {
    abort?.abort();
    return;
  }
  const w = working(offline.mine);
  if (w) await removeScreen(w.id);
}

async function change(key: string, run: () => Promise<Mine>): Promise<boolean> {
  if (offline.busy) return false;
  offline.busy = key;
  try {
    apply(await run());
    return true;
  } catch (err) {
    fail(err);
    return false;
  } finally {
    offline.busy = null;
  }
}

/** Shows one of your screens, or none (null); the others stay in the history. */
export const useScreen = (id: string | null) => change(id ?? 'none', async () => (await gql(SET_OFFLINE_SCREEN, { id })).setOfflineScreen);

export const setPlatforms = (on: { twitch?: boolean; kick?: boolean }) => change('platforms', async () => (await gql(SET_OFFLINE_SCREEN_PLATFORMS, on)).setOfflineScreenPlatforms);

export async function removeScreen(id: string): Promise<boolean> {
  const done = await change(`delete ${id}`, async () => (await gql(DELETE_OFFLINE_SCREEN, { id })).deleteOfflineScreen);
  if (done && offline.problem?.id === id) offline.problem = null;
  return done;
}
