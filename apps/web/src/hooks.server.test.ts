import type { RequestEvent } from '@sveltejs/kit';
import { describe, expect, it, vi } from 'vitest';
import { handle, handleError, handleFetch } from './hooks.server';

const { env } = vi.hoisted(() => ({ env: {} as Record<string, string | undefined> }));
vi.mock('$env/dynamic/private', () => ({ env }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));

const run = (url: string, response: Response) =>
  handle({
    event: { url: new URL(url) } as RequestEvent,
    resolve: async () => response,
  } as Parameters<typeof handle>[0]) as Promise<Response>;

describe('hooks.server security headers', () => {
  it('sets the fixed headers on every response', async () => {
    const r = await run('http://localhost/', new Response('ok'));
    expect(r.headers.get('X-Frame-Options')).toBe('DENY');
    expect(r.headers.get('Content-Security-Policy')).toBe("frame-ancestors 'none'");
    expect(r.headers.get('X-Content-Type-Options')).toBe('nosniff');
    expect(r.headers.get('Referrer-Policy')).toBe('strict-origin-when-cross-origin');
    expect(r.headers.get('Permissions-Policy')).toBe('camera=(), microphone=(), geolocation=()');
  });

  it('leaves a header the route already set alone', async () => {
    const own = new Response('ok', { headers: { 'Content-Security-Policy': "default-src 'self'", 'X-Frame-Options': 'SAMEORIGIN' } });
    const r = await run('http://localhost/', own);
    expect(r.headers.get('Content-Security-Policy')).toBe("default-src 'self'");
    expect(r.headers.get('X-Frame-Options')).toBe('SAMEORIGIN');
    expect(r.headers.get('X-Content-Type-Options')).toBe('nosniff');
  });

  it('marks rendered HTML private, no-store, and leaves other responses and own values alone', async () => {
    const html = (h: Record<string, string> = {}) => new Response('<p>x</p>', { headers: { 'content-type': 'text/html; charset=utf-8', ...h } });
    expect((await run('http://localhost/', html())).headers.get('Cache-Control')).toBe('private, no-store');
    expect((await run('http://localhost/', html({ 'Cache-Control': 'max-age=60' }))).headers.get('Cache-Control')).toBe('max-age=60');
    const asset = new Response('x', { headers: { 'content-type': 'text/javascript' } });
    expect((await run('http://localhost/a.js', asset)).headers.get('Cache-Control')).toBeNull();
  });

  it('drops the Link preload header, which made big pages too heavy for link-preview crawlers', async () => {
    const preloads = Array.from({ length: 200 }, (_, i) => `<../_app/immutable/chunks/c${i}.js>; rel="modulepreload"; nopush`).join(', ');
    const r = await run('https://cyex.tv/users/A1', new Response('<p>x</p>', { headers: { 'content-type': 'text/html', link: preloads } }));
    expect(r.headers.get('link')).toBeNull();
  });

  it('adds HSTS on https only, and keeps one a route set', async () => {
    expect((await run('http://localhost/', new Response('ok'))).headers.get('Strict-Transport-Security')).toBeNull();
    expect((await run('https://cyex.tv/', new Response('ok'))).headers.get('Strict-Transport-Security')).toBe('max-age=31536000');
    const own = new Response('ok', { headers: { 'Strict-Transport-Security': 'max-age=1' } });
    expect((await run('https://cyex.tv/', own)).headers.get('Strict-Transport-Security')).toBe('max-age=1');
  });
});

describe('hooks.server handleError', () => {
  const call = (status: number, error: unknown, message = 'x') =>
    handleError({ error, event: { route: { id: '/emotes/[id]' }, url: new URL('http://localhost/emotes/1') }, status, message } as Parameters<typeof handleError>[0]);

  it('logs the error with the route and a short id, and tells the visitor only that id', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    const boom = new Error('db password is hunter2');
    const out = (await call(500, boom)) as { message: string };
    const [head, logged] = log.mock.calls[0];
    const id = /^\[([0-9a-f]{8})\] \/emotes\/\[id\] 500$/.exec(head)?.[1];
    expect(id).toBeTruthy();
    expect(out).toEqual({ message: `Internal Error (${id})` });
    expect(logged).toBe(boom);
    log.mockRestore();
  });

  it('answers a request error with its own message, without logging it', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    expect(await call(404, new Error('Not found: /x'), 'Not Found')).toEqual({ message: 'Not Found' });
    expect(await call(405, new Error('no actions'), 'Method Not Allowed')).toEqual({ message: 'Method Not Allowed' });
    expect(log).not.toHaveBeenCalled();
    log.mockRestore();
  });
});

describe('hooks.server API requests', () => {
  const ask = async (url: string, headers: Record<string, string> = {}) => {
    const fetch = vi.fn(async (_: Request) => new Response('{}'));
    await handleFetch({
      event: { request: new Request('https://cyex.tv/', { headers }) } as RequestEvent,
      request: new Request(url, { headers: { 'cf-connecting-ip': '192.0.2.1' } }),
      fetch,
    } as unknown as Parameters<typeof handleFetch>[0]);
    return fetch.mock.calls[0][0];
  };

  it('go over the internal network, for the visitor who asked', async () => {
    env.API_INTERNAL_URL = 'http://api:8080';
    const sent = await ask('https://api.cyex.tv/v1/gql?query=x', { 'cf-connecting-ip': '203.0.113.7' });
    expect(sent.url).toBe('http://api:8080/v1/gql?query=x');
    expect(sent.headers.get('cf-connecting-ip')).toBe('203.0.113.7');
    // Without a visitor's address none is made up, and other sites are left alone.
    expect((await ask('https://api.cyex.tv/v1/gql')).headers.get('cf-connecting-ip')).toBeNull();
    expect((await ask('https://api.cyex.tv.example.com/x')).url).toBe('https://api.cyex.tv.example.com/x');
  });

  it('go to the public address when none is set', async () => {
    delete env.API_INTERNAL_URL;
    expect((await ask('https://api.cyex.tv/v1/gql')).url).toBe('https://api.cyex.tv/v1/gql');
  });
});
