import { describe, expect, it } from 'vitest';
// The CSP lives in svelte.config.js (SvelteKit sends it); these checks keep its rules from drifting.
// Loaded by a computed path so the type checker doesn't hold the config to this file's looser types.
const path = '../svelte.config.js';
const config = (await import(/* @vite-ignore */ path)).default as { kit: { csp: { mode: string; directives: Record<string, string[]> } } };

const csp = config.kit.csp.directives;

describe('Content-Security-Policy', () => {
  it('is on, and falls back to the site itself', () => {
    expect(config.kit.csp.mode).toBe('auto');
    expect(csp['default-src']).toEqual(['self']);
  });

  it('allows connections only to the site, the API and the CDN (and the dev mock in dev)', () => {
    const allowed = csp['connect-src'].filter((s) => s !== 'self');
    expect(csp['connect-src'][0]).toBe('self');
    // Our own server asks GitHub for the newest cyex deck, never the visitor's browser.
    expect(allowed.some((s) => s.includes('github'))).toBe(false);
    // Download and GIF export fetch the emote file from the CDN.
    expect(allowed).toContain('https://cdn.cyex.tv');
    // Offline screens go straight to R2, at an address that names the account and bucket: the one wildcard.
    expect(allowed).toContain('https://*.r2.cloudflarestorage.com');
    for (const origin of allowed.filter((s) => s !== 'https://*.r2.cloudflarestorage.com')) expect(origin).toMatch(/^https?:\/\/[^*]+$/);
  });

  it('allows pictures from the CDN, the API (passed-through avatars), the platforms and data/blob URLs', () => {
    expect(csp['img-src']).toEqual(
      expect.arrayContaining(['self', 'data:', 'blob:', 'https://cdn.cyex.tv', 'https://static-cdn.jtvnw.net', 'https://files.kick.com']),
    );
    expect(csp['img-src']).not.toContain('*');
  });

  it('allows the emote import previews from the three platforms’ CDNs only', () => {
    expect(csp['img-src']).toEqual(expect.arrayContaining(['https://cdn.7tv.app', 'https://cdn.betterttv.net', 'https://cdn.frankerfacez.com']));
    expect(csp['connect-src']).not.toContain('https://cdn.7tv.app');
  });

  it('shows cyex deck badge pictures from cyex-api, for pictures only', () => {
    expect(csp['img-src']).toContain('https://api.cyex.app');
    expect(csp['connect-src']).not.toContain('https://api.cyex.app');
  });

  it('plays local videos (the emote editor) and offline screens, and runs workers only from the site or blob URLs', () => {
    // The test loads the config as `vite dev` does, so the dev mock is in the list too.
    expect(csp['media-src'].filter((s) => s !== 'http://localhost:8787')).toEqual(['self', 'blob:', 'https://media.cyex.tv']);
    expect(csp['img-src']).toContain('https://media.cyex.tv');
    for (const [name, sources] of Object.entries(csp)) if (name !== 'connect-src') expect(sources.some((s) => s.includes('r2.cloudflarestorage')), name).toBe(false);
    expect(csp['worker-src']).toEqual(['self', 'blob:']);
  });

  it('never allows eval, a bare https: source, or wildcard scripts', () => {
    for (const [name, sources] of Object.entries(csp)) {
      expect(sources, name).not.toContain('unsafe-eval');
      expect(sources, name).not.toContain('*');
      expect(sources, name).not.toContain('https:');
    }
    expect(csp['script-src']).not.toContain('unsafe-inline');
    expect(csp['script-src'].filter((s) => s.startsWith('sha256-')).length).toBeGreaterThan(1); // the theme script and the image replay handler
    expect(csp['script-src'].filter((s) => s.startsWith('https:'))).toEqual([]);
  });

  it('closes the usual holes: no frames of the site, no plugins, no foreign forms or base', () => {
    expect(csp['frame-ancestors']).toEqual(['none']);
    expect(csp['object-src']).toEqual(['none']);
    expect(csp['form-action']).toEqual(['self']);
    expect(csp['base-uri']).toEqual(['self']);
    expect(csp['frame-src']).toEqual([
      'self',
      'https://polar.sh',
      'https://sandbox.polar.sh',
      'https://buy.polar.sh',
    ]);
    // Polar's overlay is bundled and makes no requests of its own: no new script or connect host.
    expect(csp['script-src'].some((s) => s.includes('polar'))).toBe(false);
    expect(csp['connect-src'].some((s) => s.includes('polar'))).toBe(false);
  });
});
