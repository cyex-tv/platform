// Changing a campaign: the API takes it whole, so the page sends it as it is now with only the change
// laid over it, and saves nothing when someone else changed it since the page showed it.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/campaigns'), params: {}, data: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { session } from '$lib/tool/session.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import Page from './+page.svelte';

const FIELDS = {
  name: 'Import thank-you', title: 'Your first month is on us', body: null, trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_DAYS', trialDays: 30, autoRenew: false, repeat: 'ONCE', enabled: true,
  startsAt: '2026-12-01T09:00:37.250Z', endsAt: null, note: 'Before the holidays',
};
const campaign = { id: 'C1', ...FIELDS, active: true, triggered: 4, started: 1, claimed: 1, createdAt: '2026-11-30T09:00:00Z', updatedAt: '2026-11-30T09:00:00Z' };
/** What the server holds now. */
let held: typeof campaign;
const op = (doc: unknown) => /(?:query|mutation)\s+(\w+)/.exec(String(doc))?.[1] ?? '';
const updates = () => gql.mock.calls.filter(([doc]) => op(doc) === 'UpdateCampaign').map(([, vars]) => vars);

beforeEach(() => {
  held = { ...campaign };
  toasts.length = 0;
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
  session.me = { id: 'ME', permissions: ['campaigns.manage'], identities: [], roles: [] } as unknown as typeof session.me;
  session.known = true;
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, vars: { input: Partial<typeof campaign> }) => {
    switch (op(doc)) {
      case 'Campaigns':
        return { campaigns: [held] };
      case 'UpdateCampaign':
        held = { ...held, ...vars.input, updatedAt: '2026-12-28T09:00:00Z' };
        return { updateCampaign: held };
      default:
        return { campaignRules: [], campaignRuleCatalog: { version: 1, events: [] } };
    }
  });
});

const toggle = () => screen.findByRole('switch', { name: 'Import thank-you on' });

describe('changing a campaign', () => {
  it('turns one off and leaves everything else as it stands, to the second', async () => {
    render(Page);
    await fireEvent.click(await toggle());
    await waitFor(() => expect(updates()).toEqual([{ id: 'C1', input: { ...FIELDS, enabled: false } }]));
  });

  it('leaves a campaign someone else changed meanwhile alone, and shows theirs', async () => {
    render(Page);
    const button = await toggle();
    held = { ...held, trialDays: 14, updatedAt: '2026-12-27T09:00:00Z' };
    await fireEvent.click(button);
    expect(await screen.findByText('14 days')).toBeTruthy();
    expect(toasts.map((t) => t.error)).toEqual([true]);
    expect(updates()).toEqual([]);
    // Seen as it is now, it can be switched.
    await fireEvent.click(await toggle());
    await waitFor(() => expect(updates()).toEqual([{ id: 'C1', input: { ...FIELDS, trialDays: 14, enabled: false } }]));
  });

  it('saves only the changed field from the form, and nothing over someone else’s change', async () => {
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Edit Import thank-you' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit campaign' });
    const days = within(dialog).getByRole('textbox', { name: /^Days/ });
    await fireEvent.input(days, { target: { value: '45' } });
    held = { ...held, note: 'Ends early', updatedAt: '2026-12-27T09:00:00Z' };
    await fireEvent.submit(dialog.querySelector('form')!);
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/Someone else changed this campaign/);
    expect(updates()).toEqual([]);

    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Edit Import thank-you' }));
    await fireEvent.input(within(dialog).getByRole('textbox', { name: /^Days/ }), { target: { value: '45' } });
    await fireEvent.submit(dialog.querySelector('form')!);
    await waitFor(() => expect(updates()).toEqual([{ id: 'C1', input: { ...FIELDS, note: 'Ends early', trialDays: 45 } }]));
  });
});
