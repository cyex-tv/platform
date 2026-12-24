import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, denied } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/campaigns') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => !denied.has(p) }));

const DAY = 86_400_000;
const iso = (d: number) => new Date(Date.now() + d * DAY).toISOString();
const make = (n: number, o: Record<string, unknown> = {}) => ({
  id: `C${n}`, name: `Campaign ${n}`, title: `Headline ${n}`, body: null, trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_TRIAL', trialDays: 30, autoRenew: false, repeat: 'ONCE',
  enabled: true, startsAt: iso(-5), endsAt: iso(20), note: null, active: true, triggered: 1200, started: 0, claimed: 0, createdAt: iso(-6), updatedAt: iso(-6), ...o,
});
let rows: ReturnType<typeof make>[] = [];

beforeEach(() => {
  denied.clear();
  rows = [make(1, { started: 96, claimed: 71 }), make(2, { enabled: false, startsAt: iso(26), endsAt: iso(57) }), make(3, { startsAt: iso(-40), endsAt: iso(-10) })];
  gql.mockReset().mockImplementation(async (q: unknown, vars?: Record<string, unknown>) => {
    // The trigger rules below the list (ADR 0060) load on their own; their own test covers them.
    const op = String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
    if (op === 'CampaignRules') return { campaignRules: [] };
    if (op === 'CampaignRuleCatalog') return { campaignRuleCatalog: { version: 1, events: [] } };
    if (!vars || !Object.keys(vars).length) return { campaigns: rows };
    if ('input' in vars && 'id' in vars) return { updateCampaign: { ...rows.find((r) => r.id === vars.id)!, ...(vars.input as object) } };
    if ('input' in vars) return { createCampaign: make(9, vars.input as Record<string, unknown>) };
    throw Object.assign(new Error('People have started claiming this campaign.'), { code: 'campaign_in_use' });
  });
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

const dialog = () => document.querySelector('dialog.campaign-dialog') as HTMLDialogElement;
const field = (label: string) => [...dialog().querySelectorAll('.adm-lv')].find((l) => l.textContent?.startsWith(label))!.querySelector('input,select,textarea') as HTMLInputElement;

describe('campaigns page', () => {
  it('lists the campaigns with state, window, reward, renewal and counts', async () => {
    render(Page);
    const row1 = (await screen.findByText('Campaign 1')).closest('tr')!;
    expect(within(row1).getByText('Active')).toBeTruthy();
    expect(row1.textContent).toContain('30 days');
    expect(row1.textContent).toContain('Trial, no renewal');
    expect(row1.textContent).toContain('1.200');
    expect(row1.textContent).toContain('96');
    expect(within(screen.getByText('Campaign 2').closest('tr')!).getByText('Draft')).toBeTruthy();
    expect(within(screen.getByText('Campaign 3').closest('tr')!).getByText('Ended')).toBeTruthy();
  });

  it('days are given at once: no renewal in the list or the form', async () => {
    rows = [make(1, { reward: 'SUBSCRIPTION_DAYS' })];
    render(Page);
    const row1 = (await screen.findByText('Campaign 1')).closest('tr')!;
    expect(row1.textContent).toContain('Given at once');
    await fireEvent.click(within(row1).getByRole('button', { name: /^Edit/ }));
    expect(field('Days').value).toBe('30');
    expect(dialog().textContent).toContain('No card, no checkout, nothing renews.');
    expect(dialog().textContent).not.toContain('Renew after the trial');
  });

  it('offers Delete only when nobody started', async () => {
    render(Page);
    const row1 = (await screen.findByText('Campaign 1')).closest('tr')!;
    expect(within(row1).queryByRole('button', { name: /^Delete/ })).toBeNull();
    expect(within(screen.getByText('Campaign 2').closest('tr')!).getByRole('button', { name: /^Delete/ })).toBeTruthy();
  });

  it('says so when there are none, and when the load fails', async () => {
    rows = [];
    const { unmount } = render(Page);
    expect(await screen.findByText('No campaigns yet')).toBeTruthy();
    unmount();
    gql.mockReset().mockRejectedValue(new Error('boom'));
    render(Page);
    // The campaigns and the triggers below them each say so.
    expect((await screen.findAllByRole('alert')).length).toBe(2);
  });

  it('is closed without the permission', async () => {
    for (const p of ['campaigns.manage', 'campaigns.view', 'campaigns.edit', 'campaigns.delete']) denied.add(p);
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New campaign/ })).toBeNull();
  });

  it('turns a campaign on from the list, sending the whole campaign with enabled flipped', async () => {
    render(Page);
    await screen.findByText('Campaign 2');
    await fireEvent.click(screen.getByRole('switch', { name: 'Campaign 2 on' }));
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as { id?: string })?.id === 'C2')).toBe(true));
    const call = gql.mock.calls.find((c) => (c[1] as { id?: string })?.id === 'C2')!;
    expect(call[1]).toMatchObject({ id: 'C2', input: { name: 'Campaign 2', title: 'Headline 2', trialDays: 30, enabled: true, autoRenew: false } });
    await vi.waitFor(() => expect((screen.getByRole('switch', { name: 'Campaign 2 on' }) as HTMLInputElement).checked).toBe(true));
  });

  it('checks the form before sending, then creates', async () => {
    render(Page);
    await fireEvent.click((await screen.findAllByRole('button', { name: /New campaign/ }))[0]);
    // Days by default; a Polar trial brings the renewal switch.
    expect(field('Reward').value).toBe('SUBSCRIPTION_DAYS');
    expect(dialog().textContent).not.toContain('Renew after the trial');
    await fireEvent.change(field('Reward'), { target: { value: 'SUBSCRIPTION_TRIAL' } });
    expect(field('Trial days').value).toBe('30');
    expect((field('Renewal') as HTMLInputElement).checked).toBe(false);
    expect(dialog().textContent).toContain('People can turn renewal on themselves');
    await fireEvent.submit(dialog().querySelector('form')!);
    expect(dialog().querySelectorAll('.ui-error').length).toBeGreaterThanOrEqual(2);
    expect(gql.mock.calls.some((c) => (c[1] as { input?: unknown })?.input)).toBe(false);
    await fireEvent.input(field('Name'), { target: { value: 'Winter' } });
    await fireEvent.input(field('Headline'), { target: { value: 'A month on us' } });
    await fireEvent.input(field('Trial days'), { target: { value: '0' } });
    await fireEvent.submit(dialog().querySelector('form')!);
    expect(dialog().textContent).toContain('Enter 1 to 1.000 days.');
    await fireEvent.input(field('Trial days'), { target: { value: '14' } });
    await fireEvent.submit(dialog().querySelector('form')!);
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as { input?: unknown })?.input)).toBe(true));
    const sent = gql.mock.calls.find((c) => (c[1] as { input?: unknown })?.input)![1] as { input: Record<string, unknown> };
    expect(sent.input).toMatchObject({ name: 'Winter', title: 'A month on us', trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_TRIAL', trialDays: 14, autoRenew: false, enabled: false, body: null, endsAt: null });
    expect(typeof sent.input.startsAt).toBe('string');
    await vi.waitFor(() => expect(screen.getByText('Winter')).toBeTruthy());
  });

  it('a rule campaign can be claimed once per platform linked; an import campaign only once', async () => {
    rows = [make(1, { trigger: 'RULES', reward: 'SUBSCRIPTION_DAYS', repeat: 'PER_TRIGGER' })];
    render(Page);
    // By the button's name: a rule campaign's name is also an option in the triggers table.
    await fireEvent.click(await screen.findByRole('button', { name: 'Edit Campaign 1' }));
    const repeat = field('Can be claimed') as unknown as HTMLSelectElement;
    expect(repeat.value).toBe('PER_TRIGGER');
    expect([...repeat.options].map((o) => o.textContent)).toEqual(['Once', 'Once per platform linked']);
    expect(dialog().textContent).toContain('The platform they signed up with doesn’t count');
    // Switched to imports: only once, and that is what is sent.
    await fireEvent.change(field('Trigger'), { target: { value: 'EMOTE_IMPORT' } });
    expect([...(field('Can be claimed') as unknown as HTMLSelectElement).options].map((o) => o.textContent)).toEqual(['Once']);
    expect((field('Can be claimed') as unknown as HTMLSelectElement).disabled).toBe(true);
    expect(dialog().textContent).toContain('An import counts once');
    await fireEvent.submit(dialog().querySelector('form')!);
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as { id?: string })?.id === 'C1')).toBe(true));
    const sent = gql.mock.calls.find((c) => (c[1] as { id?: string })?.id === 'C1')![1] as { input: Record<string, unknown> };
    expect(sent.input).toMatchObject({ trigger: 'EMOTE_IMPORT', repeat: 'ONCE' });
  });

  it('shows the server’s message when a campaign can’t be removed', async () => {
    render(Page);
    const row2 = (await screen.findByText('Campaign 2')).closest('tr')!;
    await fireEvent.click(within(row2).getByRole('button', { name: /^Delete/ }));
    const bubble = await screen.findByRole('alertdialog', { hidden: true });
    await fireEvent.click(within(bubble).getByRole('button', { hidden: true }));
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as { id?: string; input?: unknown })?.id === 'C2' && !(c[1] as { input?: unknown }).input)).toBe(true));
    expect(screen.getByText('Campaign 2')).toBeTruthy();
  });
});
