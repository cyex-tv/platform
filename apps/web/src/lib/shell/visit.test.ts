import { describe, expect, it, vi } from 'vitest';

describe('countVisit', () => {
  it('sends one cookie-less beacon per page load', async () => {
    vi.resetModules();
    Object.defineProperty(navigator, 'webdriver', { value: false, configurable: true });
    const { countVisit } = await import('./visit');
    const send = vi.fn(() => Promise.resolve(new Response(null, { status: 204 })));
    countVisit(send as unknown as typeof fetch);
    countVisit(send as unknown as typeof fetch);
    expect(send).toHaveBeenCalledTimes(1);
    const [url, init] = send.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toMatch(/\/v1\/visit$/);
    expect(init).toMatchObject({ method: 'POST', credentials: 'omit' });
    expect(init.body).toBeUndefined();
  });

  it('sends nothing from an automated browser', async () => {
    vi.resetModules();
    Object.defineProperty(navigator, 'webdriver', { value: true, configurable: true });
    const { countVisit } = await import('./visit');
    const send = vi.fn(() => Promise.resolve(new Response(null)));
    countVisit(send as unknown as typeof fetch);
    expect(send).not.toHaveBeenCalled();
    Object.defineProperty(navigator, 'webdriver', { value: false, configurable: true });
  });
});
