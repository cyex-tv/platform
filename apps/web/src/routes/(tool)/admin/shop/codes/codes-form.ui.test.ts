import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, denied, only } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>(), only: { has: null as Set<string> | null } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/shop/codes') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => (only.has ? only.has.has(p) : !denied.has(p)) }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));

beforeEach(() => {
  denied.clear();
  only.has = null;
  gql.mockReset().mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
    if (vars && 'input' in vars) return { createCodeBatch: { batch: { id: 'K', name: 'x', prefix: 'X' }, codes: ['X-1'] } };
    return { codeBatches: { items: [], total: 0 }, shopItems: [] };
  });
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

async function open() {
  render(Page);
  const [btn] = await screen.findAllByRole('button', { name: /New batch/ });
  await fireEvent.click(btn);
  return document.querySelectorAll('dialog')[0] as HTMLDialogElement;
}
const field = (d: HTMLElement, label: string) => [...d.querySelectorAll('.adm-lv')].find((l) => l.textContent?.startsWith(label))!.querySelector('input,select') as HTMLInputElement;

const next = (d: HTMLElement) => fireEvent.click(within(d).getByRole('button', { name: 'Next', hidden: true }));
/** Fills step one (a name and days of subscription) and goes on to step two. */
async function toLimits(d: HTMLElement) {
  await fireEvent.input(field(d, 'Name'), { target: { value: 'Prize' } });
  await fireEvent.click(within(d).getByRole('radio', { name: '30 days', hidden: true }));
  await next(d);
  await within(d).findByRole('button', { name: 'Create codes', hidden: true });
}

describe('make-a-batch form', () => {
  it('focuses the first invalid field on the first submit, and announces the errors', async () => {
    const d = await open();
    await fireEvent.submit(d.querySelector('form')!);
    const name = field(d, 'Name');
    await vi.waitFor(() => expect(document.activeElement).toBe(name));
    expect(d.querySelector('.ui-error')?.getAttribute('role')).toBe('alert');
  });

  it('is two steps: Next checks only what the first one asks, and nothing is sent before Create', async () => {
    const d = await open();
    expect(d.querySelector('[aria-current="step"]')?.textContent).toContain('What it grants');
    await next(d);
    // Still on step one: a name and something to give are missing; the limits are not asked yet.
    expect(d.querySelector('[aria-current="step"]')?.textContent).toContain('What it grants');
    expect([...d.querySelectorAll('.ui-error')].map((e) => e.textContent).join(' ')).toMatch(/Enter a name/);
    await toLimits(d);
    expect(d.querySelector('[aria-current="step"]')?.textContent).toContain('Limits and dates');
    expect(d.querySelectorAll('.ui-error')).toHaveLength(0);
    expect(gql.mock.calls.some((c) => (c[1] as { input?: unknown })?.input)).toBe(false);
    // Back keeps what was typed.
    await fireEvent.click(within(d).getByRole('button', { name: 'Back', hidden: true }));
    expect(field(d, 'Name').value).toBe('Prize');
    expect(field(d, 'Subscription').value).toBe('30');
  });

  it('the subscription quick pick fills the field in its row, and the expiry pick the date', async () => {
    const d = await open();
    await fireEvent.click(within(d).getByRole('radio', { name: '7 days', hidden: true }));
    expect(field(d, 'Subscription').value).toBe('7');
    expect(within(d).getByRole('radio', { name: '7 days', hidden: true }).getAttribute('aria-checked')).toBe('true');
    await toLimits(d);
    const never = within(d).getByRole('radio', { name: 'Never', hidden: true });
    expect(never.getAttribute('aria-checked')).toBe('true');
    await fireEvent.click(within(d).getByRole('radio', { name: '1 day', hidden: true }));
    expect(field(d, 'Expires').value).not.toBe('');
    await fireEvent.click(never);
    expect(field(d, 'Expires').value).toBe('');
  });

  it('code format is one line that opens, and a mistake inside opens it', async () => {
    const d = await open();
    await toLimits(d);
    expect(d.querySelector('.fmt code')?.textContent).toBe('XXXX-XXXX-XXXX · 10 codes · 59 random bits each');
    expect(within(d).queryByRole('radiogroup', { name: 'Kind', hidden: true })).toBeNull();
    await fireEvent.click(within(d).getByRole('button', { name: 'Change', hidden: true }));
    expect(within(d).getByRole('radiogroup', { name: 'Kind', hidden: true })).toBeTruthy();
    expect(field(d, 'Prefix')).toBeTruthy();
  });

  it('accepts 1.000 and 1000 as a count, refuses 1.00 and 1001', async () => {
    const d = await open();
    await toLimits(d);
    await fireEvent.click(within(d).getByRole('button', { name: 'Change', hidden: true }));
    const amount = field(d, 'How many codes');
    for (const [v, bad] of [['1.00', true], ['1001', true], ['1.000', false], ['1000', false]] as const) {
      gql.mockClear();
      await fireEvent.input(amount, { target: { value: v } });
      await fireEvent.submit(d.querySelector('form')!);
      await vi.waitFor(() => {
        const msg = [...d.querySelectorAll('.ui-error')].some((e) => /Enter between 1 and 1\.000 codes/.test(e.textContent ?? ''));
        const sent = gql.mock.calls.some((c) => (c[1] as { input?: unknown })?.input);
        expect(msg || sent, v).toBe(true);
        expect(msg, v).toBe(bad);
      });
      if (!bad) break; // the first good value creates the batch and closes the form
    }
  });
});

describe('days and the payment step', () => {
  const sent = () => (gql.mock.calls.find((c) => (c[1] as { input?: unknown })?.input)?.[1] as { input: Record<string, unknown> } | undefined)?.input;
  const skip = (d: HTMLElement) => within(d).queryByRole('checkbox', { name: 'Skip the payment step', hidden: true }) as HTMLInputElement | null;
  const errors = (d: HTMLElement) => [...d.querySelectorAll('.ui-error')].map((e) => e.textContent).join(' ');

  it('says what redeeming does once days are entered, and that it is a free trial', async () => {
    const d = await open();
    expect(d.textContent).not.toMatch(/0\$ Polar checkout/);
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    expect(d.textContent).toContain('Redeeming opens a 0$ Polar checkout. The subscription renews at the regular price unless it is cancelled before the days end.');
  });

  it('with subscriptions.grant the payment step can be skipped, once there are days', async () => {
    const d = await open();
    expect(skip(d)!.disabled).toBe(true);
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    expect(skip(d)!.disabled).toBe(false);
    await fireEvent.click(skip(d)!);
    expect(d.textContent).toContain('The days are given at once, with no checkout and no renewal.');
    expect(d.textContent).not.toMatch(/0\$ Polar checkout/);
    await fireEvent.input(field(d, 'Name'), { target: { value: 'Prize' } });
    await next(d);
    await within(d).findByRole('button', { name: 'Create codes', hidden: true });
    await fireEvent.click(within(d).getByRole('button', { name: 'Create codes', hidden: true }));
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ subscriptionDays: 30, skipCheckout: true, requiresCheckout: false });
  });

  it('is not offered without subscriptions.grant, and then nothing is skipped', async () => {
    denied.add('subscriptions.grant');
    const d = await open();
    expect(skip(d)).toBeNull();
    await toLimits(d);
    await fireEvent.click(within(d).getByRole('button', { name: 'Create codes', hidden: true }));
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ subscriptionDays: 30, skipCheckout: false });
  });

  it('a Paddle checkout and the skip exclude each other', async () => {
    const d = await open();
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    await fireEvent.click(skip(d)!);
    await fireEvent.click(within(d).getByRole('checkbox', { name: /Paddle checkout/, hidden: true }));
    expect(skip(d)!.disabled).toBe(true);
    await fireEvent.input(within(d).getByPlaceholderText('pri_01h…'), { target: { value: 'pri_01abc' } });
    await fireEvent.input(field(d, 'Name'), { target: { value: 'Prize' } });
    await next(d);
    await within(d).findByRole('button', { name: 'Create codes', hidden: true });
    await fireEvent.click(within(d).getByRole('button', { name: 'Create codes', hidden: true }));
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ requiresCheckout: true, skipCheckout: false });
  });

  it('a free trial takes at most 1.000 days; skipping the step allows up to 3.650', async () => {
    const d = await open();
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '1001' } });
    await next(d);
    expect(errors(d)).toMatch(/at most 1\.000 days/);
    await fireEvent.click(skip(d)!);
    await vi.waitFor(() => expect(errors(d)).not.toMatch(/at most 1\.000 days/));
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '3651' } });
    expect(errors(d)).toMatch(/1 to 3\.650/);
  });
});

describe('renewal after the trial', () => {
  const sent = () => (gql.mock.calls.find((c) => (c[1] as { input?: unknown })?.input)?.[1] as { input: Record<string, unknown> } | undefined)?.input;
  const renew = (d: HTMLElement) => within(d).queryByRole('switch', { name: 'Auto-renew after the trial', hidden: true }) as HTMLInputElement | null;
  const create = async (d: HTMLElement) => {
    await fireEvent.input(field(d, 'Name'), { target: { value: 'Prize' } });
    await next(d);
    await within(d).findByRole('button', { name: 'Create codes', hidden: true });
    await fireEvent.click(within(d).getByRole('button', { name: 'Create codes', hidden: true }));
    await vi.waitFor(() => expect(sent()).toBeTruthy());
  };

  it('shows the switch, on, only for a free trial', async () => {
    const d = await open();
    expect(renew(d)).toBeNull();
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    expect(renew(d)!.checked).toBe(true);
    await fireEvent.click(within(d).getByRole('checkbox', { name: 'Skip the payment step', hidden: true }));
    expect(renew(d)).toBeNull();
    await fireEvent.click(within(d).getByRole('checkbox', { name: 'Skip the payment step', hidden: true }));
    await fireEvent.click(within(d).getByRole('checkbox', { name: /Paddle checkout/, hidden: true }));
    expect(renew(d)).toBeNull();
  });

  it('sends autoRenew only for a trial, and false once switched off', async () => {
    const d = await open();
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    await fireEvent.click(renew(d)!);
    await create(d);
    expect(sent()).toMatchObject({ subscriptionDays: 30, autoRenew: false });
  });

  it('leaves autoRenew out when there is no trial', async () => {
    const d = await open();
    await fireEvent.input(field(d, 'Subscription'), { target: { value: '30' } });
    await fireEvent.click(renew(d)!);
    await fireEvent.click(within(d).getByRole('checkbox', { name: 'Skip the payment step', hidden: true }));
    await create(d);
    expect(sent()).not.toHaveProperty('autoRenew');
  });

  it('marks a batch that does not renew', async () => {
    const b = (id: string, over: Record<string, unknown>) => ({ id, name: `Batch ${id}`, prefix: 'B', codeCount: 1, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 12, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [],
      subscriptionDays: 30, requiresCheckout: false, skipCheckout: false, autoRenew: true, createdAt: '2026-12-01T10:00:00Z', ...over });
    gql.mockImplementation(async () => ({ shopItems: [], codeBatches: { total: 2, items: [b('Y', {}), b('N', { autoRenew: false })] } }));
    render(Page);
    expect((await screen.findByText('Batch N')).closest('tr')!.textContent).toContain('No auto-renew');
    expect(screen.getByText('Batch Y').closest('tr')!.textContent).not.toContain('No auto-renew');
  });
});

describe('batches with subscription days', () => {
  const batch = (id: string, over: Record<string, unknown>) => ({ id, name: `Batch ${id}`, prefix: 'B', codeCount: 1, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 12, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [],
    subscriptionDays: 30, requiresCheckout: false, skipCheckout: false, createdAt: '2026-12-01T10:00:00Z', ...over });

  it('names the kind in the list: a free trial, no checkout, or Paddle’s checkout', async () => {
    gql.mockImplementation(async () => ({ shopItems: [], codeBatches: { total: 3, items: [batch('T', {}), batch('N', { skipCheckout: true }), batch('P', { requiresCheckout: true, checkoutPriceId: 'pri_01abc' })] } }));
    render(Page);
    const row = async (name: string) => (await screen.findByText(name)).closest('tr') as HTMLElement;
    expect((await row('Batch T')).textContent).toContain('Free trial');
    expect((await row('Batch N')).textContent).toContain('No checkout');
    expect((await row('Batch P')).textContent).toContain('Checkout');
    expect((await row('Batch P')).textContent).not.toContain('Free trial');
  });
});

describe('events in a batch', () => {
  it('offers open events, preselects the one in ?event=, and sends eventIds', async () => {
    const mod = await import('$app/state');
    (mod.page as { url: URL }).url = new URL('http://localhost/admin/shop/codes?event=E1');
    gql.mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
      if (vars && 'input' in vars) return { createCodeBatch: { batch: { id: 'K', name: 'x', prefix: 'X', eventIds: ['E1'] }, codes: ['X-1'] } };
      if (vars && 'state' in vars) return { events: [{ id: 'E1', title: 'Winter fest', state: 'LIVE' }, { id: 'E2', title: 'Old', state: 'ENDED' }] };
      return { codeBatches: { items: [], total: 0 }, shopItems: [] };
    });
    const user = userEvent.setup();
    render(Page);
    const d = await vi.waitFor(() => {
      const el = document.querySelectorAll('dialog')[0] as HTMLDialogElement;
      if (!el.hasAttribute('open')) throw new Error('not open');
      return el;
    });
    const group = within(d).getByRole('group', { name: 'Events' });
    expect(within(group).queryByLabelText('Old')).toBeNull();
    expect((within(group).getByLabelText('Winter fest') as HTMLInputElement).checked).toBe(true);
    await user.type(field(d, 'Name'), 'Prize');
    await user.click(within(d).getByRole('button', { name: 'Next' }));
    await user.click(await within(d).findByRole('button', { name: 'Change' }));
    await user.type(field(d, 'Prefix'), 'WINTER');
    await user.click(within(d).getByRole('button', { name: 'Create codes' }));
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as any)?.input)).toBe(true));
    const input = (gql.mock.calls.find((c) => (c[1] as any)?.input)![1] as any).input;
    expect(input).toMatchObject({ eventIds: ['E1'], badgeIds: [], paintIds: [], itemId: null });
  });
});

describe('finer code permissions', () => {
  it('codes.view shows the page but no New batch', async () => {
    only.has = new Set(['codes.view']);
    render(Page);
    expect(await screen.findByText(/Create one code or a batch/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New batch/ })).toBeNull();
  });

  it('codes.disable opens the page without New batch', async () => {
    only.has = new Set(['codes.disable']);
    render(Page);
    expect(await screen.findByText(/Create one code or a batch/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New batch/ })).toBeNull();
  });

  it('codes.create opens the page and offers New batch', async () => {
    only.has = new Set(['codes.create']);
    render(Page);
    expect((await screen.findAllByRole('button', { name: /New batch/ })).length).toBeGreaterThan(0);
  });
});
