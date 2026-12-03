// The mock's image URLs name the host it listens on.
import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

describe('mock config', () => {
  it('BASE follows MOCK_HOST and PORT', async () => {
    vi.stubEnv('MOCK_HOST', '127.0.0.1');
    vi.stubEnv('PORT', '8886');
    const { BASE } = await import('./mock/config.mjs');
    expect(BASE).toBe('http://127.0.0.1:8886');
  });
  it('BASE is localhost without MOCK_HOST', async () => {
    vi.stubEnv('MOCK_HOST', '');
    delete process.env.MOCK_HOST;
    vi.stubEnv('PORT', '8787');
    const { BASE } = await import('./mock/config.mjs');
    expect(BASE).toBe('http://localhost:8787');
  });
  it('a listen-on-all address says localhost, and an IPv6 host is bracketed', async () => {
    const { hostForUrls } = await import('./mock/config.mjs');
    expect(hostForUrls('::')).toBe('localhost');
    expect(hostForUrls('0.0.0.0')).toBe('localhost');
    expect(hostForUrls('::1')).toBe('[::1]');
    expect(new URL('/x', `http://${hostForUrls('::')}:8787`).host).toBe('localhost:8787');
  });
});
