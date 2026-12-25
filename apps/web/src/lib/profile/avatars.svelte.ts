// Your profile pictures (ADR 0051), shared by the quick upload button on your profile's picture
// and the Profile picture tab, so both show the same thing at once: an upload started in one
// shows its progress in the other, and the new picture replaces the old one on every picture of
// yours on screen (the header, the profile head) without a reload.
import { ApiError, gql, uploadAvatar } from '$lib/api';
import { DELETE_AVATAR, MY_AVATARS, SET_AVATAR, SET_AVATAR_ANIMATED } from '$lib/queries';
import type { MyAvatarsFieldsFragment } from '$lib/gql/graphql';
import { notify } from '$lib/tool/notices.svelte';
import { loadMe } from '$lib/tool/session.svelte';
import { typedPicture, untyped } from '$lib/picture-file';
import { forgetProfile } from './data.svelte';

export type Mine = MyAvatarsFieldsFragment;
export type Picture = Mine['pictures'][number];

/** How long an upload's files may take before the tab says so (they take seconds). */
const PROCESS_WAIT_MS = 60_000;
const POLL_MS = 1_500;

/** The file types the file picker offers; the server sniffs the bytes anyway. */
export const ACCEPT = 'image/png,image/apng,image/gif,image/webp,image/avif,image/jpeg,.avif';

export const avatars = $state<{
  mine: Mine | null;
  loading: boolean;
  /** An upload is on its way: `share` of the bytes sent, then `processing` while the files are made. */
  upload: { share: number; processing: boolean } | null;
  /** What your pictures show now, once something here changed it (undefined: the page's own data). */
  shown: string | null | undefined;
  busy: string | null;
}>({ mine: null, loading: false, upload: null, shown: undefined, busy: null });

/** The picture you show: the custom one while you subscribe and it is ready, else your connection's. */
export function effective(mine: Mine | null): string | null {
  if (!mine) return null;
  const current = mine.pictures.find((p) => p.id === mine.currentId);
  if (mine.subscribed && current?.state === 'READY') {
    const f = current.files;
    // Marked as the API marks an account's URL, so reduced motion asks for the still only here.
    return mine.animated && f.animatedUrl ? `${f.animatedUrl}#animated` : f.staticUrl;
  }
  return mine.fallbackAvatar ?? null;
}

/** The message for an upload refused in the browser before any byte is sent; null when it may go. */
export function precheck(file: File, mine: Mine | null): string | null {
  if (!/^image\/(png|apng|gif|webp|avif|jpeg)$/.test(file.type) && file.type !== '') return 'Use a GIF, PNG, APNG, JPEG, WebP or AVIF picture.';
  const max = mine?.limits.maxBytes ?? 8 * 1024 * 1024;
  if (file.size > max) return `That file is over ${Math.round(max / (1024 * 1024))} MB. Use a smaller one.`;
  return null;
}

function apply(next: Mine) {
  avatars.mine = next;
  avatars.shown = effective(next);
}

/** Loads (or reloads) your pictures. */
export async function loadMine(): Promise<Mine> {
  avatars.loading = true;
  try {
    const r = await gql(MY_AVATARS, {});
    apply(r.myAvatars);
    return r.myAvatars;
  } finally {
    avatars.loading = false;
  }
}

/** The header and other cached pages pick up the new picture. */
async function spread() {
  forgetProfile();
  await loadMe({ fresh: true }).catch(() => {});
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let abort: AbortController | null = null;

/** Stops an upload while its bytes are on their way (nothing is kept). */
export function cancelUpload() {
  abort?.abort();
}

/**
 * Uploads `file` as your picture: progress while it is sent, then `processing` until its files
 * are made, then it shows everywhere. Errors are toasts. Resolves true when the picture is ready.
 */
export async function upload(file: File): Promise<boolean> {
  if (avatars.upload) return false;
  const refused = precheck(file, avatars.mine);
  if (refused) {
    notify(refused, true);
    return false;
  }
  avatars.upload = { share: 0, processing: false };
  abort = new AbortController();
  try {
    const picture = untyped(file) ? await typedPicture(file) : file;
    await uploadAvatar(
      picture,
      (share) => {
        if (avatars.upload) avatars.upload.share = share;
      },
      { signal: abort.signal },
    );
    abort = null;
    avatars.upload = { share: 1, processing: true };
    // The upload is first in the list. It becomes your picture once its files are made; your
    // old one shows until then.
    let mine = await loadMine();
    const id = mine.pictures[0]?.id;
    const started = Date.now();
    const uploaded = () => mine.pictures.find((p) => p.id === id);
    while (uploaded()?.state === 'PROCESSING' && Date.now() - started < PROCESS_WAIT_MS) {
      await wait(POLL_MS);
      mine = await loadMine();
    }
    const done = uploaded();
    if (done?.state === 'FAILED') {
      notify(done.error ?? "That picture couldn't be processed. Try another file.", true);
      return false;
    }
    if (done?.state === 'PROCESSING') {
      notify('Your picture is still processing. It shows as soon as it is ready.');
      return false;
    }
    await spread();
    return true;
  } catch (err) {
    const message = err instanceof ApiError ? err.message : "Couldn't upload the picture. Try again.";
    if (!(err instanceof ApiError && err.code === 'aborted')) notify(message, true);
    return false;
  } finally {
    abort = null;
    avatars.upload = null;
  }
}

async function change<T>(key: string, run: () => Promise<T>, pick: (r: T) => Mine): Promise<boolean> {
  if (avatars.busy) return false;
  avatars.busy = key;
  try {
    apply(pick(await run()));
    await spread();
    return true;
  } catch (err) {
    notify(err instanceof ApiError ? err.message : "Couldn't save that. Try again.", true);
    return false;
  } finally {
    avatars.busy = null;
  }
}

/** Shows one of your pictures, or none (null: your connection's picture). */
export const pick = (id: string | null) =>
  change(id ?? 'off', () => gql(SET_AVATAR, { id }), (r) => r.setAvatar);

export const setAnimated = (animated: boolean) =>
  change('animated', () => gql(SET_AVATAR_ANIMATED, { animated }), (r) => r.setAvatarAnimated);

export const remove = (id: string) =>
  change(`del:${id}`, () => gql(DELETE_AVATAR, { id }), (r) => r.deleteAvatar);
