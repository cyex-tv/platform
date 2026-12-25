import { describe, expect, it, vi } from 'vitest';
import { answer, appClient, isHttpsRedirect, isLoopback, listener, readRequest, redirectHost } from './app-auth';

const query = (pairs: Record<string, string>) => new URLSearchParams(pairs);
const good = {
  client_id: 'cyex-deck',
  redirect_uri: 'http://127.0.0.1:53682/callback',
  code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
  code_challenge_method: 'S256',
  state: 'xyz',
};

describe('app sign-in', () => {
  it('takes loopback redirects only', () => {
    expect(isLoopback('http://127.0.0.1:53682/callback')).toBe(true);
    expect(isLoopback('http://[::1]:8080/callback')).toBe(true);
    // A registered app picks its own path (ADR 0083).
    expect(isLoopback('http://127.0.0.1:53682/oauth/done')).toBe(true);
    for (const bad of [
      'https://127.0.0.1:53682/callback',
      'http://localhost:53682/callback',
      'http://127.0.0.1.evil.example/callback',
      'http://127.0.0.1:53682/callback?x=1',
      'http://u@127.0.0.1:53682/callback',
      'not a url',
    ]) {
      expect(isLoopback(bad), bad).toBe(false);
    }
  });

  it('reads the request from the query', () => {
    expect(readRequest(query(good))).toEqual({
      clientId: 'cyex-deck',
      redirectUri: good.redirect_uri,
      codeChallenge: good.code_challenge,
      codeChallengeMethod: 'S256',
      state: 'xyz',
    });
    expect(readRequest(query({ ...good, state: '' }))).toBeNull();
    expect(readRequest(query({ ...good, code_challenge_method: 'plain' }))).toBeNull();
    expect(readRequest(query({ ...good, redirect_uri: 'http://evil.example/callback' }))).toBeNull();
    expect(readRequest(query({ ...good, redirect_uri: 'https://bot.example.com/cyex/callback?a=1' }))?.redirectUri).toBe('https://bot.example.com/cyex/callback?a=1');
    expect(readRequest(query({ ...good, redirect_uri: 'https://u@bot.example.com/cb' }))).toBeNull();
    expect(readRequest(query({ ...good, redirect_uri: 'https://bot.example.com/cb#x' }))).toBeNull();
    expect(listener(good.redirect_uri)).toBe('127.0.0.1:53682');
  });

  it('takes https redirects of websites', () => {
    expect(isHttpsRedirect('https://bot.example.com/cyex/callback')).toBe(true);
    for (const bad of ['http://bot.example.com/cb', 'https://u:p@bot.example.com/cb', 'https://bot.example.com/cb#f', 'javascript:alert(1)', 'nope']) expect(isHttpsRedirect(bad), bad).toBe(false);
    expect(redirectHost('https://bot.example.com/cyex/callback')).toBe('bot.example.com');
    expect(redirectHost('http://127.0.0.1:53682/callback')).toBeNull();
  });

  it('knows unknown clients', async () => {
    const f = vi.fn(async () => new Response('{"error":"unknown_client","message":"x"}', { status: 404 }));
    expect(await appClient('nope', f as unknown as typeof fetch)).toBeNull();
  });

  it('only follows an answer that goes back to the loopback', async () => {
    const request = readRequest(query(good))!;
    const ok = vi.fn(async (_url: string, _init?: RequestInit) => Response.json({ location: `${good.redirect_uri}?code=abc&state=xyz` }));
    expect(await answer(request, ['sets.emotes'], true, ok as unknown as typeof fetch)).toBe(`${good.redirect_uri}?code=abc&state=xyz`);
    expect(JSON.parse(String(ok.mock.calls[0][1]?.body))).toMatchObject({ scopes: ['sets.emotes'], allow: true });
    const web = vi.fn(async () => Response.json({ location: 'https://bot.example.com/cyex/callback?code=abc&state=xyz' }));
    expect(await answer(request, ['sets.emotes'], true, web as unknown as typeof fetch)).toBe('https://bot.example.com/cyex/callback?code=abc&state=xyz');
    const evil = vi.fn(async () => Response.json({ location: 'http://evil.example/?code=abc' }));
    await expect(answer(request, ['sets.emotes'], true, evil as unknown as typeof fetch)).rejects.toThrow();
    const out = vi.fn(async () => new Response('{"error":"signed_out","message":"Sign in"}', { status: 401 }));
    await expect(answer(request, ['sets.emotes'], true, out as unknown as typeof fetch)).rejects.toMatchObject({ code: 'signed_out' });
  });
});
