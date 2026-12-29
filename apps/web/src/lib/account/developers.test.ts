import { describe, expect, it } from 'vitest';
import { appHint, appPayload, appProblem, APP_SCOPES, MAX_APPS, redirectPathProblem, redirectUriProblem, deliveryLine, eventLabel, keyHint, urlProblem, usageBars, usageLine, usageTotals, webhookState, WEBHOOK_EVENTS } from './developers';

const NOW = new Date('2026-11-26T12:00:00Z');

describe('API key usage', () => {
  it('fills 30 days, oldest first, with zeros between', () => {
    const bars = usageBars([{ day: '2026-11-26', requests: 5 }, { day: '2026-11-20', requests: 2 }, { day: '2026-10-01', requests: 99 }], NOW);
    expect(bars).toHaveLength(30);
    expect(bars[0].day).toBe('2026-10-28');
    expect(bars[29]).toEqual({ day: '2026-11-26', requests: 5 });
    expect(bars.find((b) => b.day === '2026-11-20')?.requests).toBe(2);
    expect(bars.reduce((n, b) => n + b.requests, 0)).toBe(7);
  });
  it('sums the window and today', () => {
    expect(usageTotals([{ day: '2026-11-26', requests: 1200 }, { day: '2026-11-25', requests: 34 }], NOW)).toEqual({ total: 1234, today: 1200 });
    expect(usageLine([{ day: '2026-11-25', requests: 12345 }], NOW)).toBe('12.345 requests in 30 days, 0 today');
    expect(usageLine([{ day: '2026-11-26', requests: 1 }], NOW)).toBe('1 request in 30 days, 1 today');
    expect(usageLine([], NOW)).toBe('0 requests in 30 days, 0 today');
  });
  it('says when a key was made and used', () => {
    expect(keyHint({ createdAt: '2026-11-20T10:00:00Z', lastUsedAt: null })).toMatch(/^Made 2026\/11\/2\d \d\d:\d\d, never used$/);
    expect(keyHint({ createdAt: '2026-11-20T10:00:00Z', lastUsedAt: '2026-11-21T10:00:00Z' })).toContain('last used 2026/11/2');
  });
});

describe('webhooks', () => {
  it('names every event and the state', () => {
    expect(WEBHOOK_EVENTS).toHaveLength(9);
    expect(eventLabel('COSMETIC_RELEASED')).toBe('New cosmetic released');
    expect(eventLabel('SET_EMOTE_ADDED')).toBe('Emote added');
    expect(eventLabel('SOMETHING_NEW')).toBe('SOMETHING_NEW');
    expect(webhookState({ enabled: true, failedDeliveries: 0 })).toBe('On');
    expect(webhookState({ enabled: true, failedDeliveries: 2 })).toBe('On, 2 failed in a row');
    expect(webhookState({ enabled: false, disabledReason: 'manual', failedDeliveries: 0 })).toBe('Off');
    expect(webhookState({ enabled: false, disabledReason: 'failures', failedDeliveries: 5 })).toBe('Off: too many failed deliveries');
    expect(webhookState({ enabled: false, disabledReason: 'blocked', failedDeliveries: 0 })).toBe('Off: account blocked');
    expect(webhookState({ enabled: false, disabledReason: 'editor_removed', failedDeliveries: 0 })).toBe('Off: its editor can’t manage the channel any more');
  });
  it('describes deliveries', () => {
    expect(deliveryLine({ state: 'delivered', attempts: 1, responseStatus: 204, durationMs: 1234 })).toBe('Delivered · 204 · 1.234 ms');
    expect(deliveryLine({ state: 'failed', attempts: 8, error: 'timed out', durationMs: 10000 })).toBe('Failed · timed out · 8 attempts · 10.000 ms');
    expect(deliveryLine({ state: 'pending', attempts: 0 })).toBe('Waiting');
  });
  it('checks URLs before sending', () => {
    expect(urlProblem('https://hooks.example.com/x')).toBeNull();
    expect(urlProblem('')).toMatch(/Enter a webhook URL/);
    expect(urlProblem('http://hooks.example.com')).toMatch(/https/);
    expect(urlProblem('nope')).toMatch(/valid URL/);
    expect(urlProblem('https://a:b@example.com')).toMatch(/password/);
    expect(urlProblem('https://example.com:8443/x')).toMatch(/443/);
    expect(urlProblem('https://example.com:443/x')).toBeNull();
  });
});

describe('developer apps', () => {
  const ok = { name: 'My app', description: '', homepage: '', scopes: ['sets.emotes'], deviceSignIn: true, redirectPath: '', redirectUris: [] as string[] };

  it('limits and scopes match the API', () => {
    expect(MAX_APPS).toBe(5);
    expect(APP_SCOPES.map((s) => s.id)).toEqual(['sets.emotes', 'channels.active_set', 'editors.read', 'cosmetics.select']);
  });

  it('accepts a valid app and trims it into the payload', () => {
    expect(appProblem(ok)).toBeNull();
    expect(appPayload({ ...ok, name: '  My app ', homepage: ' https://example.com ', redirectPath: ' /callback ' })).toEqual({
      name: 'My app',
      description: null,
      homepage: 'https://example.com',
      scopes: ['sets.emotes'],
      deviceSignIn: true,
      redirectPath: '/callback',
      redirectUris: [],
    });
  });

  it('checks the name', () => {
    expect(appProblem({ ...ok, name: ' a ' })).toMatch(/2 to 40/);
    expect(appProblem({ ...ok, name: 'x'.repeat(41) })).toMatch(/2 to 40/);
    expect(appProblem({ ...ok, name: 'bad\u200Bname' })).toMatch(/invisible/);
    expect(appProblem({ ...ok, name: 'bad\nname' })).toMatch(/invisible/);
  });

  it('checks description, homepage and scopes', () => {
    expect(appProblem({ ...ok, description: 'x'.repeat(201) })).toMatch(/200/);
    expect(appProblem({ ...ok, homepage: 'http://example.com' })).toMatch(/https/);
    expect(appProblem({ ...ok, homepage: 'https://u:p@example.com' })).toMatch(/username/);
    expect(appProblem({ ...ok, homepage: 'nope' })).toMatch(/valid/);
    expect(appProblem({ ...ok, scopes: [] })).toMatch(/at least one/);
    expect(appProblem({ ...ok, scopes: ['admin'] })).toMatch(/at least one/);
  });

  it('checks the redirect path and that some sign-in way is on', () => {
    for (const bad of ['callback', '/a b', '/a//b', '/a/../b', '/' + 'a'.repeat(100), '/ä']) expect(redirectPathProblem(bad), bad).not.toBeNull();
    for (const good of ['', '/', '/callback', '/a-b_c.d~e/f']) expect(redirectPathProblem(good), good).toBeNull();
    expect(appProblem({ ...ok, deviceSignIn: false })).toMatch(/device sign-in/);
    expect(appProblem({ ...ok, deviceSignIn: false, redirectPath: '/callback' })).toBeNull();
    expect(appProblem({ ...ok, deviceSignIn: false, redirectUris: ['https://bot.example.com/cyex/callback'] })).toBeNull();
  });

  it('checks the https redirect URIs', () => {
    for (const bad of ['http://example.com/cb', 'https://u:p@example.com/cb', 'https://example.com/cb#x', 'https://localhost/cb', 'https://app.localhost/cb', 'https://127.0.0.1/cb', 'https://[::1]/cb', 'nope', 'https://example.com/' + 'a'.repeat(300)])
      expect(redirectUriProblem(bad), bad).not.toBeNull();
    expect(redirectUriProblem('https://bot.example.com/cyex/callback?x=1')).toBeNull();
    const uris = ['a', 'b', 'c', 'd', 'e', 'f'].map((x) => `https://${x}.example.com/cb`);
    expect(appProblem({ ...ok, redirectUris: uris })).toMatch(/at most 5/);
    expect(appProblem({ ...ok, redirectUris: ['https://a.example.com/cb', 'https://a.example.com/cb'] })).toMatch(/once/);
  });

  it('describes an app in words', () => {
    expect(appHint({ scopes: ['sets.emotes', 'cosmetics.select'], deviceSignIn: true, redirectPath: '/callback' })).toBe(
      'Manage emotes in sets you can edit, Choose your cosmetics. Device sign-in on, Browser sign-in at /callback.',
    );
  });
});
