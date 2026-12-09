import { describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: { PUBLIC_SITE_URL: 'https://cyex.tv/' } }));

const { channelMeta, emoteMeta, missingMeta, profileMeta, setMeta, siteMeta, SET_IMAGES } = await import('./meta');

const file = (name: string) => ({ name, format: 'WEBP', scale: 1, width: 32, height: 32, size: 100, isStatic: false });
const pic = (id: string, animated = false) => ({
  host: `https://cdn.cyex.tv/emote/${id}`,
  animated,
  files: [file('1x.webp'), file('4x.webp'), ...(animated ? [file('1x_static.webp'), file('4x_static.webp')] : [])],
});
const emote = (over: Record<string, unknown> = {}) => ({
  id: 'E1',
  name: 'catJam',
  state: 'APPROVED',
  visibility: 'PUBLIC',
  channelCount: 1234,
  flags: { private: false, zeroWidth: false },
  owner: { displayName: 'lumen_fox' },
  createdAt: '2026-11-02T12:00:00Z',
  ...pic('E1', true),
  ...over,
});

describe('emote card', () => {
  it('names the emote, its kind, uploader, date, state and channels, shown big and moving at 4x', () => {
    const m = emoteMeta(emote());
    expect(m.title).toBe('catJam');
    expect(m.description).toBe('Animated emote\nUploaded by: lumen_fox\nUploaded: 2026/11/02\nChannels: 1.234\nStatus: Approved');
    expect(m.url).toBe('https://cyex.tv/emotes/E1');
    expect(m.images).toEqual([{ url: 'https://cdn.cyex.tv/emote/E1/4x.webp', alt: 'catJam', width: 32, height: 32 }]);
    expect(m.card).toBe('summary_large_image');
    expect(m.noindex).toBe(false);
  });

  it('a still, zero-width emote in no channel says so plainly', () => {
    const m = emoteMeta(emote({ ...pic('E1'), channelCount: 0, flags: { private: false, zeroWidth: true } }));
    expect(m.description).toBe('Still emote, zero-width\nUploaded by: lumen_fox\nUploaded: 2026/11/02\nChannels: 0\nStatus: Approved');
    expect(m.images[0].url).toBe('https://cdn.cyex.tv/emote/E1/4x.webp');
  });

  it('unlisted, private and pending emotes keep a preview but stay out of search', () => {
    expect(emoteMeta(emote({ visibility: 'UNLISTED' })).noindex).toBe(true);
    expect(emoteMeta(emote({ visibility: 'PRIVATE' })).noindex).toBe(true);
    expect(emoteMeta(emote({ flags: { private: true, zeroWidth: false } })).noindex).toBe(true);
    expect(emoteMeta(emote({ state: 'PENDING' })).noindex).toBe(true);
    expect(emoteMeta(emote({ state: 'PENDING', channelCount: 0 })).description).toContain('Status: Waiting for review');
  });

  it('links the uploader’s profile as the author, and leaves the Uploaded by line to it', () => {
    const m = emoteMeta(emote({ owner: { id: 'A9', displayName: 'lumen_fox' }, tags: ['cat', 'dance'], flags: { private: false, zeroWidth: false, wide: true } }));
    expect(m.author).toEqual({ name: 'lumen_fox', url: 'https://cyex.tv/users/A9' });
    expect(m.description).toBe('Animated emote, wide\nUploaded: 2026/11/02\nChannels: 1.234\nStatus: Approved\nTags: cat, dance');
  });

  it('a picture still processing falls back to the site card', () => {
    const m = emoteMeta(emote({ host: '', files: [] }));
    expect(m.images[0].url).toBe('https://cyex.tv/og.png');
    expect(m.card).toBe('summary_large_image');
  });
});

describe('set card', () => {
  const set = (n: number, over: Record<string, unknown> = {}) => ({
    id: 'S1',
    name: 'Main',
    visibility: 'LISTED',
    capacity: 1000,
    slotsUsed: n,
    owner: { displayName: 'quietoak' },
    emotes: Array.from({ length: n }, (_, i) => ({ name: `e${i}`, emote: { name: `own${i}`, ...pic(`X${i}`) } })),
    ...over,
  });

  it('leads with its first emotes (as named in the set) and says how full it is', () => {
    const m = setMeta(set(7));
    expect(m.images).toHaveLength(SET_IMAGES);
    expect(m.images[0]).toEqual({ url: 'https://cdn.cyex.tv/emote/X0/4x.webp', alt: 'e0', width: 32, height: 32 });
    expect(m.description).toBe('Emote set\nBy: quietoak\nSlots: 7 of 1.000 used\nIncludes: e0, e1, e2 and more');
    expect(m.url).toBe('https://cyex.tv/sets/S1');
  });

  it('an animated emote in a set moves in the preview', () => {
    const s = set(2);
    s.emotes[0].emote = { name: 'own0', ...pic('X0', true) };
    expect(setMeta(s).images[0].url).toBe('https://cdn.cyex.tv/emote/X0/4x.webp');
  });

  it('an empty set gets the site card; unlisted and private ones are not indexed', () => {
    expect(setMeta(set(0)).images[0].url).toBe('https://cyex.tv/og.png');
    expect(setMeta(set(0)).description).toBe('Emote set\nBy: quietoak\nSlots: 0 of 1.000 used');
    expect(setMeta(set(2, { visibility: 'UNLISTED' })).noindex).toBe(true);
    expect(setMeta(set(2, { visibility: 'PRIVATE' })).noindex).toBe(true);
    expect(setMeta(set(2)).noindex).toBe(false);
  });
});

describe('profile and channel cards', () => {
  const profile = {
    account: { id: 'A1', displayName: 'nora_byte', avatar: 'https://static-cdn.jtvnw.net/a.png' },
    identities: [{ platform: 'TWITCH', login: 'nora_byte' }, { platform: 'KICK', login: 'nora' }],
    activeSets: [{}],
  };

  it('a profile: avatar, platforms, emotes made, channels', () => {
    const m = profileMeta(profile, 1);
    expect(m.description).toBe('Streams on: Twitch and Kick\nEmotes made: 1\nChannels using cyex.tv: 1');
    expect(m.author).toEqual({ name: 'nora_byte on Twitch', url: 'https://www.twitch.tv/nora_byte' });
    expect(m.images[0].url).toBe('https://static-cdn.jtvnw.net/a.png');
    expect(m.type).toBe('profile');
    expect(m.url).toBe('https://cyex.tv/users/A1');
  });

  const badgeImage = (animated: boolean) => ({
    host: 'https://cdn.cyex.tv/badge/B1',
    ready: true,
    files: [
      { name: '1x.webp', width: 18, height: 18 },
      { name: '4x.webp', width: 72, height: 72 },
      { name: 'original.webp', width: 112, height: 112 },
      ...(animated ? [{ name: 'original_static.webp', width: 112, height: 112 }] : []),
    ],
  });

  it('a profile names the badge and paint it wears', () => {
    const m = profileMeta(profile, 2, { badge: { name: 'Crest', image: badgeImage(true) }, paint: { name: 'Aurora' } });
    expect(m.description).toBe('Streams on: Twitch and Kick\nBadge: Crest\nPaint: Aurora\nEmotes made: 2\nChannels using cyex.tv: 1');
    expect(m.images[0].url).toBe('https://static-cdn.jtvnw.net/a.png');
  });

  it('without an avatar, the badge it wears is the picture, at its original size and moving', () => {
    const noAvatar = { ...profile, account: { ...profile.account, avatar: null } };
    const m = profileMeta(noAvatar, 0, { badge: { name: 'Crest', image: badgeImage(true) }, paint: null });
    expect(m.images).toEqual([{ url: 'https://cdn.cyex.tv/badge/B1/original.webp', alt: 'Crest', width: 112, height: 112 }]);
    expect(m.card).toBe('summary');
    expect(m.description).toBe('Streams on: Twitch and Kick\nBadge: Crest\nEmotes made: 0\nChannels using cyex.tv: 1');
  });

  it('a profile with nothing yet, no avatar', () => {
    const m = profileMeta({ ...profile, account: { ...profile.account, avatar: null }, identities: [], activeSets: [] }, 0);
    expect(m.description).toBe('Emotes made: 0\nChannels using cyex.tv: 0');
    expect(m.author).toBeUndefined();
    expect(m.card).toBe('summary_large_image');
  });

  it('a channel: its set and size, with a lowercase canonical address', () => {
    const c = { platform: 'TWITCH', login: 'Nora_Byte', account: { displayName: 'nora_byte', avatar: null } };
    const m = channelMeta(c, { name: 'Main', emotes: [{}, {}] });
    expect(m.title).toBe('nora_byte on Twitch');
    expect(m.description).toBe('Emote set: “Main”\nEmotes: 2');
    expect(m.author).toEqual({ name: 'nora_byte on Twitch', url: 'https://www.twitch.tv/nora_byte' });
    expect(m.url).toBe('https://cyex.tv/channels/twitch/nora_byte');
    expect(channelMeta(c, null).description).toBe('nora_byte hasn’t picked an emote set for their Twitch chat yet.');
  });
});

describe('site card', () => {
  it('every other page: the wide mark picture, no og:title of its own', () => {
    const m = siteMeta('/search');
    expect(m.title).toBeUndefined();
    expect(m.images[0]).toMatchObject({ url: 'https://cyex.tv/og.png', width: 1200, height: 630 });
    expect(m.url).toBe('https://cyex.tv/search');
  });

  it('a missing thing is never indexed', () => {
    expect(missingMeta('/emotes/x', 'No emote here')).toMatchObject({ noindex: true, title: 'No emote here' });
  });

  it('names with direction controls are cleaned', () => {
    expect(emoteMeta(emote({ name: 'a‮b' })).title).toBe('ab');
  });
});

describe('oEmbed author line', async () => {
  const { allowedAuthorUrl, oembedBody, oembedHref } = await import('./oembed');
  const site = 'https://cyex.tv';

  it('names the author only for a profile here or a Twitch or Kick channel', () => {
    expect(allowedAuthorUrl('https://cyex.tv/users/A1', site)).toBe(true);
    expect(allowedAuthorUrl('https://www.twitch.tv/nora_byte', site)).toBe(true);
    expect(allowedAuthorUrl('https://kick.com/nora', site)).toBe(true);
    for (const bad of ['https://evil.example/users/A1', 'https://cyex.tv/admin', 'http://www.twitch.tv/x', 'https://www.twitch.tv/x?y=1', 'javascript:alert(1)', 'https://cyex.tv/users/A1/sets', 'nope'])
      expect(allowedAuthorUrl(bad, site), bad).toBe(false);
  });

  it('round-trips the author through the link <Meta> writes', () => {
    const href = oembedHref(site, { name: 'nora & co', url: 'https://cyex.tv/users/A1' });
    expect(oembedBody(new URL(href).searchParams, site)).toEqual({
      version: '1.0', type: 'link', provider_name: 'cyex.tv', provider_url: 'https://cyex.tv/',
      author_name: 'nora & co', author_url: 'https://cyex.tv/users/A1',
    });
    expect(oembedBody(new URLSearchParams({ author: 'x', author_url: 'https://evil.example/' }), site)).not.toHaveProperty('author_name');
  });
});
