import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { slotRules } from '$lib/sets/slots-live.svelte';

const { gql, denied } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/slots') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => !denied.has(p) }));

const SAVED = { base: 1000, step: 50, max: 2500, updatedAt: '2027-03-11T10:00:00.000Z', updatedBy: { id: '1', displayName: 'nora_byte' } };
const op = (q: unknown) => String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
const calls = (name: string) => gql.mock.calls.filter((c) => op(c[0]) === name);
let refuse = false;

beforeEach(() => {
  denied.clear();
  refuse = false;
  gql.mockReset().mockImplementation(async (q: unknown, vars?: { input: typeof SAVED }) => {
    if (op(q) === 'EmoteSlotSettings') return { emoteSlotSettings: SAVED };
    if (op(q) === 'EmoteSlotPreview') return { emoteSlotPreview: { accounts: 1200, sets: 1340, kept: 1 } };
    if (op(q) === 'SetEmoteSlotSettings') {
      if (refuse) throw new Error('That didn’t work.');
      return { setEmoteSlotSettings: { settings: { ...SAVED, ...vars!.input }, accounts: 1200, sets: 1340 } };
    }
    throw new Error(`unexpected ${op(q)}`);
  });
});

const box = (id: string) => document.getElementById(`sl-${id}`) as HTMLInputElement;
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const type = (id: string, value: string) => fireEvent.input(box(id), { target: { value } });
const row = (name: string) => [...screen.getByRole('rowheader', { name }).closest('tr')!.querySelectorAll('td')].map((c) => c.textContent);

describe('emote slots page', () => {
  it('shows the numbers and what people get, now and new', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('base').value).toBe('1.000'));
    expect(document.body.textContent).toContain('Last changed 2027/03/11 by nora_byte.');
    expect(button('Save').disabled).toBe(true);
    await type('base', '1500');
    await type('step', '100');
    await type('max', '3.000');
    expect(row('Not subscribed')).toEqual(['1.000', '1.500']);
    expect(row('On subscribing')).toEqual(['1.050', '1.600']);
    expect(row('After 1 year')).toEqual(['1.650', '2.800']);
    expect(row('The most is reached')).toEqual(['29 months', '14 months']);
    expect(await screen.findByText('Raises 1.340 sets of 1.200 accounts. 1 set with a number of its own stays as it is.')).toBeTruthy();
    // Asked once the typing rests, not per box.
    expect(calls('EmoteSlotPreview').at(-1)![1]).toEqual({ input: { base: 1500, step: 100, max: 3000 } });
  });

  it('keeps Save off while a number is out of range', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('base').value).toBe('1.000'));
    await type('base', '2600');
    expect(await screen.findByText('The most must be between 2.600 and 10.000.')).toBeTruthy();
    expect(button('Save').disabled).toBe(true);
    expect(calls('EmoteSlotPreview')).toHaveLength(0);
  });

  it('asks before saving, keeps the question open on a failure, and hands the numbers to the site', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('base').value).toBe('1.000'));
    await type('base', '1500');
    await fireEvent.click(button('Save'));
    expect(calls('SetEmoteSlotSettings')).toHaveLength(0);
    refuse = true;
    await fireEvent.click(await screen.findByRole('button', { name: 'Save for everyone' }));
    expect(await screen.findByText('That didn’t work.')).toBeTruthy();
    refuse = false;
    await fireEvent.click(button('Save for everyone'));
    await vi.waitFor(() => expect(slotRules().base).toBe(1500));
    expect(calls('SetEmoteSlotSettings').at(-1)![1]).toEqual({ input: { base: 1500, step: 50, max: 2500 } });
    expect(button('Save').disabled).toBe(true);
  });

  it('only shows them with slots.view', async () => {
    denied.add('slots.manage');
    render(Page);
    await vi.waitFor(() => expect(box('base').value).toBe('1.000'));
    expect(box('base').readOnly).toBe(true);
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(document.body.textContent).toContain('Requires the “Change emote slots” permission');
  });
});
