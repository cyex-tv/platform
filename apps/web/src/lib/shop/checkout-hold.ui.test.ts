// The full-screen notice while a checkout runs in another tab: waiting, done and ran out.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CheckoutHold from './CheckoutHold.svelte';
import { dateTime } from '$lib/format';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const url = 'https://checkout.stripe.com/c/pay/cs_1';
beforeEach(() => vi.useFakeTimers({ now: new Date('2026-12-30T12:00:00Z'), shouldAdvanceTime: true }));
afterEach(() => vi.useRealTimers());

function show(over: Record<string, unknown> = {}) {
  const onreopen = vi.fn();
  const onclose = vi.fn();
  const props = { open: true, name: 'Stream trial', days: 14, heldUntil: '2026-12-30T14:00:00Z', url, blocked: false, state: 'waiting' as const, until: null, onreopen, onclose, ...over };
  return { ...render(CheckoutHold, props), props, onreopen, onclose };
}
const said = () => (screen.getByRole('dialog').textContent ?? '').replace(/\s+/g, ' ');

describe('CheckoutHold', () => {
  it('shows nothing while closed', () => {
    show({ open: false });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('waiting: names the time, the time left and that nothing is added yet', () => {
    show();
    expect(screen.getByRole('heading', { name: 'Finish the checkout to get your reward' })).toBeTruthy();
    expect(said()).toContain(dateTime('2026-12-30T14:00:00Z'));
    expect(said()).toMatch(/2 h|1 h|120 min|119 min|1:59|2:00/);
    expect(said()).toMatch(/nothing is added/i);
    expect(said()).toMatch(/same code/i);
    expect(said()).toMatch(/(doesn.t|does not|won.t) count as used/i);
    expect(screen.queryByRole('link', { name: /checkout/i })).toBeNull();
  });

  it('counts the time left down', async () => {
    show();
    const before = said();
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(said()).not.toBe(before);
    expect(said()).toContain(dateTime('2026-12-30T14:00:00Z'));
  });

  it('asks to reopen or close', async () => {
    const { onreopen, onclose } = show();
    await fireEvent.click(screen.getByRole('button', { name: 'Open checkout again' }));
    expect(onreopen).toHaveBeenCalledTimes(1);
    expect(onclose).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Finish later' }));
    expect(onclose).toHaveBeenCalledTimes(1);
    expect(onreopen).toHaveBeenCalledTimes(1);
  });

  it('tells the page when Escape closes it', async () => {
    const { onclose } = show();
    await fireEvent.keyDown(document, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('blocked: offers the checkout as a normal link', () => {
    show({ blocked: true });
    const link = screen.getByRole('link', { name: /checkout/i });
    expect(link.getAttribute('href')).toBe(url);
    // A plain link in this tab, which no blocker stops.
    expect(link.getAttribute('target')).toBeNull();
    expect(link.getAttribute('rel')).toMatch(/noopener/);
  });

  it('done: the reward is added and the subscription is a link away', () => {
    show({ state: 'done', until: '2027-01-13T12:00:00Z' });
    expect(said()).toMatch(/added/i);
    expect(screen.getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
    expect(screen.queryByRole('button', { name: 'Open checkout again' })).toBeNull();
    expect(said()).not.toMatch(/nothing is added/i);
  });

  it('ended: nothing was charged and the code can be tried again', () => {
    show({ state: 'ended', blocked: true });
    expect(said()).toMatch(/nothing was charged/i);
    expect(said()).toMatch(/again/i);
    expect(screen.queryByRole('button', { name: 'Open checkout again' })).toBeNull();
    expect(screen.queryByRole('link', { name: /checkout/i })).toBeNull();
  });
});
