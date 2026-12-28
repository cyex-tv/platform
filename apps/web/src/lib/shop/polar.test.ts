import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const themeState = vi.hoisted(() => ({ light: false }));
vi.mock('$lib/shell/theme.svelte', () => ({ theme: themeState }));

type Listener = (e: { preventDefault(): void }) => void;
const created = vi.hoisted(() => ({
  create: undefined as undefined | ((url: string, options?: { theme?: string }) => Promise<unknown>),
}));
vi.mock('@polar-sh/checkout/embed', () => ({
  PolarEmbedCheckout: { create: (url: string, options?: { theme?: string }) => created.create!(url, options) },
}));

import { LOAD_MS, openPayment, openPolar } from './polar';

function overlay() {
  const listeners = new Map<string, Listener>();
  return {
    listeners,
    close: vi.fn(),
    addEventListener: (name: string, fn: Listener) => void listeners.set(name, fn),
  };
}

describe('Polar overlay', () => {
  beforeEach(() => {
    vi.stubGlobal('window', {});
    themeState.light = false;
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('opens the link in the site theme', async () => {
    const o = overlay();
    const create = vi.fn().mockResolvedValue(o);
    created.create = create;
    await openPolar('https://polar.sh/checkout/x', () => {});
    expect(create).toHaveBeenCalledWith('https://polar.sh/checkout/x', { theme: 'dark' });
    themeState.light = true;
    await openPolar('https://polar.sh/checkout/y', () => {});
    expect(create).toHaveBeenLastCalledWith('https://polar.sh/checkout/y', { theme: 'light' });
  });

  it('success stops the redirect, closes the window and reports; close reports', async () => {
    const o = overlay();
    created.create = vi.fn().mockResolvedValue(o);
    const heard: string[] = [];
    await openPolar('https://polar.sh/checkout/x', (e) => heard.push(e.name));
    const event = { preventDefault: vi.fn() };
    o.listeners.get('success')!(event);
    expect(event.preventDefault).toHaveBeenCalled();
    expect(o.close).toHaveBeenCalled();
    o.listeners.get('close')!({ preventDefault() {} });
    expect(heard).toEqual(['success', 'close']);
  });

  it('rejects when the checkout page does not load in time', async () => {
    vi.useFakeTimers();
    created.create = vi.fn().mockReturnValue(new Promise(() => {}));
    const result = openPolar('https://polar.sh/checkout/x', () => {});
    const caught = result.catch((e: Error) => e.message);
    await vi.advanceTimersByTimeAsync(LOAD_MS + 1);
    expect(await caught).toBe('Polar checkout did not load');
  });

  it('rejects when the overlay fails', async () => {
    created.create = vi.fn().mockRejectedValue(new Error('frame blocked'));
    await expect(openPolar('https://polar.sh/checkout/x', () => {})).rejects.toThrow('frame blocked');
  });
});

describe('openPayment', () => {
  it('sends the tab to Stripe’s page, and hears a return by the Back button as closed', async () => {
    const assign = vi.fn();
    const heard: Record<string, (e: unknown) => void> = {};
    vi.stubGlobal('window', { location: { assign }, addEventListener: (n: string, f: (e: unknown) => void) => (heard[n] = f), removeEventListener: (n: string) => delete heard[n] });
    const names: string[] = [];
    await openPayment('https://checkout.stripe.com/c/pay/cs_1', (e) => names.push(e.name));
    expect(assign).toHaveBeenCalledWith('https://checkout.stripe.com/c/pay/cs_1');
    heard.pageshow({ persisted: false });
    expect(names).toEqual([]);
    heard.pageshow({ persisted: true });
    expect(names).toEqual(['close']);
    expect(heard.pageshow).toBeUndefined();
    vi.unstubAllGlobals();
  });
});
