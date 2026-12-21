import { expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import MetaTags from './components/Meta.svelte';
import type { EmoteFieldsFragment } from './gql/graphql';
import { emoteCard, profileCard, revision, withCard } from './share-card';
import { emoteMeta } from './meta';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const e = {
  id: '123', name: 'Cloud', createdAt: '2026-12-21T00:30:00+02:00', state: 'APPROVED', processing: 'READY', animated: true,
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

it('includes the UTC upload date in the artwork and alt text', () => {
  const card = emoteCard(e)!;
  expect(card.uploaded).toBe('2026/12/20');
  expect(withCard(emoteMeta(e), card).images[0].alt).toContain('Uploaded 2026/12/20');
  expect(emoteCard({ ...e, createdAt: '' })?.uploaded).toBeNull();
});

it('keeps the title and artwork without repeating the card in description tags', () => {
  const profile = { account: { id: '1', displayName: 'Moon' }, identities: [] } as unknown as Parameters<typeof profileCard>[0];
  const look: Parameters<typeof profileCard>[2] = {
    badge: null,
    paint: {
      id: '2', name: 'Aurora', kind: 'LINEAR_GRADIENT', color: '#00cc99', shape: 'CIRCLE', angle: 90,
      repeat: false, stops: [], shadows: [], image: null, createdAt: e.createdAt, requiresSubscription: false,
    },
  };
  const card = profileCard(profile, 8, look);
  expect(card.paint?.name).toBe('Aurora');
  expect(revision(card)).not.toBe(revision({ ...card, paint: { ...card.paint!, name: 'Dawn' } }));
  const base = { ...emoteMeta(e), description: 'Text fallback' };
  for (const image of [card, emoteCard(e)!]) {
    const meta = withCard({ ...base, title: image.name }, image);
    const { head } = render(MetaTags, { props: { meta } });
    expect(head).toContain('property="og:title" content="' + image.name + '"');
    expect(head).toContain('property="og:image:alt"');
    expect(head).not.toContain('description"');
    if (image.kind === 'profile') expect(head).toContain('Paint Aurora');
  }
  expect(render(MetaTags, { props: { meta: withCard(base, null) } }).head).toContain('content="Text fallback"');
});
