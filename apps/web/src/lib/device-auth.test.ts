import { describe, expect, it, vi } from 'vitest';
import { approveCode, formatCode, homepageHost, isCompleteCode, lookupCode, madeBy, normalizeCode } from './device-auth';

describe('device codes', () => {
  it('normalises any case, dash and spaces', () => {
    for (const v of ['bcdf-ghjk', ' BCDFGHJK ', 'bcdf ghjk', 'BcDf-GhJk']) expect(normalizeCode(v), v).toBe('BCDFGHJK');
    expect(normalizeCode('BCDFGHJKLM')).toBe('BCDFGHJK');
    expect(normalizeCode('AEIO-1234')).toBe('');
  });

  it('formats as you type', () => {
    expect(formatCode('bcd')).toBe('BCD');
    expect(formatCode('bcdfg')).toBe('BCDF-G');
    expect(formatCode('bcdfghjk')).toBe('BCDF-GHJK');
  });

  it('knows a complete code', () => {
    expect(isCompleteCode('bcdf-ghjk')).toBe(true);
    expect(isCompleteCode('BCDFGHJ')).toBe(false);
    expect(isCompleteCode('BCDF-GHJA')).toBe(false);
  });

  it('shows who made the app and where its homepage is', () => {
    expect(madeBy({ builtIn: true, ownerName: null })).toBe('cyex.tv');
    expect(madeBy({ builtIn: false, ownerName: 'lumen_fox' })).toBe('lumen_fox');
    expect(homepageHost('https://app.example.com/x')).toBe('app.example.com');
    expect(homepageHost('http://example.com')).toBeNull();
    expect(homepageHost(null)).toBeNull();
  });
});

describe('device sign-in calls', () => {
  const client = { clientId: 'cyex_app_x', name: 'My app', scopes: [], builtIn: false, ownerName: 'lumen_fox', description: null, homepage: null };

  it('looks a code up with the cookie and the cleaned code', async () => {
    const f = vi.fn(async (_url: string, _init?: RequestInit) => Response.json({ userCode: 'BCDF-GHJK', client, scopes: [] }));
    const r = await lookupCode('bcdf-ghjk', f as unknown as typeof fetch);
    expect(r.client.name).toBe('My app');
    expect(f.mock.calls[0][0]).toContain('/v1/auth/app/device/lookup?user_code=BCDFGHJK');
    expect(f.mock.calls[0][1]?.credentials).toBe('include');
  });

  it('turns the API errors into messages', async () => {
    const bad = vi.fn(async () => new Response('{"error":"device_code_invalid","message":"That code is expired or already used."}', { status: 404 }));
    await expect(lookupCode('BCDFGHJK', bad as unknown as typeof fetch)).rejects.toMatchObject({ code: 'device_code_invalid', message: 'That code is expired or already used.' });
    const out = vi.fn(async () => new Response('{"error":"signed_out","message":"Sign in"}', { status: 401 }));
    await expect(lookupCode('BCDFGHJK', out as unknown as typeof fetch)).rejects.toMatchObject({ code: 'signed_out' });
    const many = vi.fn(async () => new Response('{"error":"too_many_code_attempts","message":"x"}', { status: 429 }));
    await expect(approveCode('BCDFGHJK', [], true, many as unknown as typeof fetch)).rejects.toMatchObject({ code: 'too_many_code_attempts' });
    const plain = vi.fn(async () => new Response('slow down', { status: 429 }));
    await expect(lookupCode('BCDFGHJK', plain as unknown as typeof fetch)).rejects.toMatchObject({ code: 'rate_limited' });
    const down = vi.fn(async () => Promise.reject(new TypeError('fetch failed')));
    await expect(lookupCode('BCDFGHJK', down as unknown as typeof fetch)).rejects.toMatchObject({ code: 'offline' });
  });

  it('approves with the normalised code', async () => {
    const f = vi.fn(async (_url: string, _init?: RequestInit) => Response.json({ allowed: true, clientName: 'My app' }));
    expect(await approveCode('bcdf-ghjk', ['editors.read'], true, f as unknown as typeof fetch)).toBe('My app');
    expect(JSON.parse(String(f.mock.calls[0][1]?.body))).toEqual({ userCode: 'BCDFGHJK', scopes: ['editors.read'], allow: true });
  });
});
