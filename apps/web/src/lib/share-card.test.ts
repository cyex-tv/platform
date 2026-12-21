import { expect, it, vi } from 'vitest';
import type { EmoteFieldsFragment } from './gql/graphql';
import { emoteCard, revision, withCard } from './share-card';
import { emoteMeta } from './meta';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const e = {
  id: '123', name: 'Cloud', state: 'APPROVED', processing: 'READY', animated: true,
  visibility: 'PUBLIC', tags: [], channelCount: 12, host: 'https://cdn.cyex.tv/emotes/a',
  flags: { zeroWidth: false, private: false, wide: false }, files: [{ name: '1x.webp' }],
} as unknown as EmoteFieldsFragment;

it('versions the image on visual changes without rerendering for every count', () => {
  const card = emoteCard(e)!;
  const meta = withCard(emoteMeta(e), card);
  expect(meta.images[0].url).toContain('/cards/emote/123/v1-');
  expect(meta.images[0].url).toMatch(/\.gif$/);
  expect(card.flags).toEqual([]);
  expect(revision({ ...card, total: '13' })).toBe(revision(card));
  const unlisted = emoteCard({ ...e, visibility: 'UNLISTED', flags: { ...e.flags, zeroWidth: true } })!;
  expect(unlisted.flags).toEqual(['Zero width', 'Unlisted']);
  expect(revision(unlisted)).not.toBe(revision(card));
});

it('excludes private, deleted, pending and incomplete assets from the renderer', () => {
  expect(emoteCard({ ...e, visibility: 'PRIVATE' })).toBeNull();
  expect(emoteCard({ ...e, flags: { ...e.flags, private: true } })).toBeNull();
  expect(emoteCard({ ...e, files: [] })).toBeNull();
  expect(emoteCard({ ...e, state: 'PENDING' })).toBeNull();
  expect(emoteCard({ ...e, deleted: { at: '2026-12-21' } })).toBeNull();
});
