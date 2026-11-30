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
const field = (d: HTMLElement, label: string) => [...d.querySelectorAll('label.adm-lv')].find((l) => l.textContent?.startsWith(label))!.querySelector('input,select') as HTMLInputElement;

describe('make-a-batch form', () => {
  it('focuses the first invalid field on the first submit, and announces the errors', async () => {
    const d = await open();
    await fireEvent.submit(d.querySelector('form')!);
    const name = field(d, 'Name');
    await vi.waitFor(() => expect(document.activeElement).toBe(name));
    expect(d.querySelector('.ui-error')?.getAttribute('role')).toBe('alert');
  });

  it('accepts 1.000 and 1000 as a count, refuses 1.00 and 1001', async () => {
    const d = await open();
    const amount = field(d, 'How many codes');
    for (const [v, bad] of [['1.000', false], ['1000', false], ['1.00', true], ['1001', true]] as const) {
      await fireEvent.input(amount, { target: { value: v } });
      await fireEvent.submit(d.querySelector('form')!);
      const msg = [...d.querySelectorAll('.ui-error')].some((e) => /Enter between 1 and 1\.000 codes/.test(e.textContent ?? ''));
      expect(msg, v).toBe(bad);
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
    await user.type(field(d, 'Prefix'), 'WINTER');
    await user.click(within(d).getByRole('button', { name: 'Create codes' }));
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as any)?.input)).toBe(true));
    const input = (gql.mock.calls.find((c) => (c[1] as any)?.input)![1] as any).input;
    expect(input).toMatchObject({ eventIds: ['E1'], badgeIds: [], paintIds: [], itemId: null });
  });
});
