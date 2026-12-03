import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/shop/codes') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: () => true }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));

beforeEach(() => {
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
