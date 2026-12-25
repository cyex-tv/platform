import { reuse } from './card-store';
import type { Rendered } from './card-cache';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cdnUrl, gqlPublic } from '$lib/api';
import { ACCOUNT_COSMETICS, ACCOUNT_PROFILE, EMOTE, SEARCH_BY_OWNER } from '$lib/queries';
import { emoteCard, profileCard, revision, type Card } from '$lib/share-card';

// No event.fetch, cookies, forwarded headers or URL-provided media. Use the same anonymous
// persisted queries as the page, even when someone requests the image while signed in.
async function read(kind: string, id: string) {
  const timeout = AbortSignal.timeout(3000);
  const request: typeof fetch = (input, init) => fetch(input, {
    ...init, signal: init?.signal ? AbortSignal.any([timeout, init.signal]) : timeout,
  });
  if (kind === 'emote') {
    const { emote } = await gqlPublic(EMOTE, { id }, request);
    if (!emote || emote.id !== id || emote.mergedInto) return null;
    const card = emoteCard(emote);
    if (!card?.owner) return card;
    const creator = await gqlPublic(ACCOUNT_PROFILE, { accountId: card.owner }, request);
    return { ...card, roleColor: creator.accountProfile?.roleColor };
  }
  const { accountProfile } = await gqlPublic(ACCOUNT_PROFILE, { accountId: id }, request);
  if (!accountProfile || accountProfile.account.id !== id) return null;
  const [{ accountCosmetics }, { searchEmotes }] = await Promise.all([
    gqlPublic(ACCOUNT_COSMETICS, { accountIds: [id] }, request),
    gqlPublic(SEARCH_BY_OWNER, { owner: id, page: 1, perPage: 1, sort: 'TOP' }, request),
  ]);
  return profileCard(accountProfile, searchEmotes.total, accountCosmetics.find(c => c.accountId === id) ?? null);
}

// Run native decoders off the request loop. Exit releases their buffers, even on timeout.
export function render(card: Card): Promise<Buffer> {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, ['--max-old-space-size=96', 'cards/worker.mjs'], {
      windowsHide: true, timeout: 6500, killSignal: 'SIGKILL',
      env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, VIPS_CONCURRENCY: '1', DISABLE_SYSTEM_FONTS_LOAD: '1', RAYON_NUM_THREADS: '1' },
      stdio: ['pipe', 'pipe', 'ignore'],
    });
    const chunks: Buffer[] = [];
    let size = 0;
    child.on('error', reject);
    child.stdin.on('error', reject);
    child.stdout.on('data', (chunk: Buffer) => {
      size += chunk.length;
      if (size > 3_100_000) child.kill('SIGKILL');
      else chunks.push(chunk);
    });
    child.on('close', code => {
      if (code !== 0 || !size || size > 3_100_000) reject(new Error('Preview unavailable'));
      else resolve(Buffer.concat(chunks, size));
    });
    child.stdin.end(JSON.stringify({ card, cdn: cdnUrl() }));
  });
}

export async function loadCard(kind: string, id: string, visitor: string, previous?: Rendered | null) {
  const card = await read(kind, id);
  if (!card) return null;
  // Recheck emote visibility and flags after one minute, but keep the expensive
  // image when the API still describes the same card.
  const signature = JSON.stringify(card);
  if (previous?.signature === signature && Date.now() - previous.renderedAt < 3_600_000) return previous;
  const image = await reuse(signature, visitor, () => render(card));
  const etag = '"' + createHash('sha256').update(image).digest('base64url') + '"';
  return { revision: revision(card), image, etag, signature, renderedAt: Date.now() };
}
