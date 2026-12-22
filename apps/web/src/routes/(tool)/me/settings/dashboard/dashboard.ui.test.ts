// The Channel dashboard (owner, 2026/12/22): the Active sets card (no Browse emotes, the platform
// as an icon, "x slots open", Add platform under the rows) and the Schedules and Channel settings
// buttons, each opening its pop-up with the channels you may manage; a button you lack the
// permission for is not there.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { session } from '$lib/tool/session.svelte';
import { signInPlatforms } from '$lib/shell/signin-platforms.svelte';

const { gql, gqlPublic, replaceState, pageState } = vi.hoisted(() => ({
  gql: vi.fn(),
  gqlPublic: vi.fn(),
  replaceState: vi.fn(),
  pageState: { url: new URL('http://x/me/settings/dashboard'), state: {} },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: (...a: unknown[]) => gql(...a),
  gqlPublic: (...a: unknown[]) => gqlPublic(...a),
  onSignedOut: () => () => {},
}));
vi.mock('$app/state', () => ({ page: pageState }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), replaceState, invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const op = (q: unknown) => String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
const owner = { id: 'ME', displayName: 'seryxx' };
const ch = (platform: string, id: string, account = owner, login = account.displayName) =>
  ({ platform, platformChannelId: id, login, activeSetId: 'S1', separateSets: true, allowPersonalEmotes: true, modifiers: 'ALL', account });
const SET = { id: 'S1', name: 'seryxx', kind: 'CHANNEL', owner: { id: 'ME' } };
const ANA = { id: 'ANA', displayName: 'ana' };

function answer(data: { myChannels: unknown[]; editorChannels?: unknown[]; editorOf?: unknown[]; editorSets?: unknown[] }) {
  gql.mockImplementation(async (q: unknown) => {
    switch (op(q)) {
      case 'MyChannels':
        return { mySets: [SET], editorChannels: [], editorSets: [], editorOf: [], ...data };
      case 'ChannelActivatableSets':
        return { channelActivatableSets: [{ account: { ...owner, avatar: null }, sets: [{ id: 'S1', name: 'seryxx', visibility: 'LISTED', capacity: 1_000_000, slotsUsed: 31 }] }] };
      case 'ChannelSetSchedules':
        return { channelSetSchedules: { schedules: [], activeSetId: 'S1', activeSetName: 'seryxx', runningId: null, next: null } };
      case 'ChannelWebhooks':
        return { channelWebhooks: [] };
      default:
        return {};
    }
  });
}

beforeEach(() => {
  signInPlatforms.forget();
  gqlPublic.mockResolvedValue({ signInPlatforms: ['TWITCH', 'KICK', 'DISCORD'] });
  session.me = { id: 'ME', identities: [{ platform: 'TWITCH', displayName: 'seryxx', login: 'seryxx' }], permissions: [], roles: [] } as unknown as typeof session.me;
  pageState.url = new URL('http://x/me/settings/dashboard');
});
afterEach(() => {
  cleanup();
  gql.mockReset();
  replaceState.mockReset();
  session.me = null;
});

describe('the Active sets card', () => {
  it('shows the platform as an icon, the set row and "slots open", without Browse emotes', async () => {
    answer({ myChannels: [ch('TWITCH', 't1')] });
    render(Page);
    expect(await screen.findByRole('img', { name: 'Twitch, seryxx' })).toBeTruthy();
    // No platform name in the card (the pop-ups' channel picker still names channels).
    expect(within(screen.getByRole('region', { name: 'Active sets' })).queryByText('Twitch · seryxx')).toBeNull();
    expect(screen.getByRole('combobox', { name: 'Active set for Twitch · seryxx' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Edit set' })).toBeTruthy();
    expect(screen.getByText('999.969 slots open')).toBeTruthy();
    expect(screen.queryByText(/ free$/)).toBeNull();
    expect(screen.queryByText('Browse emotes')).toBeNull();
    expect(screen.queryByText('Link another platform')).toBeNull();
    expect(screen.queryByText('Schedules and channel settings')).toBeNull();
  });

  it('offers Add platform under the rows, a menu of what isn’t linked (Kick, Discord)', async () => {
    answer({ myChannels: [ch('TWITCH', 't1')] });
    render(Page);
    const add = await screen.findByRole('button', { name: 'Add platform' });
    // Under the platform rows, before the channel tools.
    const row = screen.getByRole('img', { name: 'Twitch, seryxx' }).closest('.picker')!;
    expect(row.compareDocumentPosition(add) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await fireEvent.click(add);
    const items = await screen.findAllByRole('menuitem');
    expect(items.map((i) => i.textContent?.trim())).toEqual(['Kick', 'Discord']);
    expect(items[0].getAttribute('href')).toContain('/v1/auth/kick/login');
    expect(items[0].getAttribute('href')).toContain('link=true');
  });

  it('links the one platform left straight away, and hides once all are linked', async () => {
    answer({ myChannels: [ch('TWITCH', 't1')] });
    session.me = { ...session.me!, identities: [{ platform: 'TWITCH' }, { platform: 'DISCORD' }] } as unknown as typeof session.me;
    const first = render(Page);
    const add = await screen.findByRole('link', { name: 'Add Kick' });
    expect(add.getAttribute('href')).toContain('/v1/auth/kick/login');
    first.unmount();
    session.me = { ...session.me!, identities: [{ platform: 'TWITCH' }, { platform: 'KICK' }, { platform: 'DISCORD' }] } as unknown as typeof session.me;
    render(Page);
    await screen.findByRole('img', { name: 'Twitch, seryxx' });
    expect(screen.queryByRole('button', { name: 'Add platform' })).toBeNull();
    expect(screen.queryByRole('link', { name: /^Add / })).toBeNull();
  });
});

describe('Schedules and Channel settings', () => {
  it('are two buttons, each opening its pop-up on this page', async () => {
    answer({ myChannels: [ch('TWITCH', 't1')] });
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Schedules' }));
    const sched = await screen.findByRole('dialog', { name: 'Schedules' });
    expect(within(sched).getByRole('combobox', { name: 'Channel' })).toBeTruthy();
    expect(await within(sched).findByRole('button', { name: 'Add schedule' })).toBeTruthy();
    await fireEvent.click(within(sched).getByRole('button', { name: 'Done' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Channel settings' }));
    const settings = await screen.findByRole('dialog', { name: 'Channel settings' });
    expect(within(settings).getByRole('radiogroup', { name: 'Emote modifiers in your chat' })).toBeTruthy();
  });

  it('the channel picker switches what the pop-up shows', async () => {
    answer({
      myChannels: [ch('TWITCH', 't1')],
      editorChannels: [{ ...ch('KICK', 'a1', ANA), allowPersonalEmotes: false }],
      editorOf: [{ account: { id: 'ANA' }, permissions: ['CHANNELS'] }],
    });
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Channel settings' }));
    const dlg = await screen.findByRole('dialog', { name: 'Channel settings' });
    const pick = within(dlg).getByRole('combobox', { name: 'Channel' }) as HTMLSelectElement;
    expect([...pick.options].map((o) => o.textContent)).toEqual(['Twitch · seryxx', 'Kick · ana']);
    expect((within(dlg).getByRole('checkbox', { name: 'Personal emotes' }) as HTMLInputElement).checked).toBe(true);
    await fireEvent.change(pick, { target: { value: 'kick:a1' } });
    await waitFor(() => expect(within(dlg).getByRole('radiogroup', { name: 'Emote modifiers in this chat' })).toBeTruthy());
    expect((within(dlg).getByRole('checkbox', { name: 'Personal emotes' }) as HTMLInputElement).checked).toBe(false);
  });

  it('a button you lack the permission for is not there', async () => {
    // No channel of your own; you edit ana with Set schedules only: nothing to change in Channel settings.
    answer({ myChannels: [], editorChannels: [ch('TWITCH', 'a1', ANA)], editorOf: [{ account: { id: 'ANA' }, permissions: ['SCHEDULES'] }] });
    const first = render(Page);
    expect(await screen.findByRole('button', { name: 'Schedules' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Channel settings' })).toBeNull();
    first.unmount();
    // A grant that doesn't reach the channels at all: neither.
    answer({ myChannels: [], editorChannels: [ch('TWITCH', 'a1', ANA)], editorOf: [{ account: { id: 'ANA' }, permissions: ['PROFILE'] }] });
    render(Page);
    expect(await screen.findByRole('link', { name: 'Open connections' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Schedules' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Channel settings' })).toBeNull();
  });

  it('shows a Sets editor the schedules read-only: no Add schedule', async () => {
    answer({ myChannels: [], editorChannels: [ch('TWITCH', 'a1', ANA)], editorOf: [{ account: { id: 'ANA' }, permissions: ['SETS'] }], editorSets: [{ ...SET, owner: { id: 'ANA' } }] });
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Schedules' }));
    const dlg = await screen.findByRole('dialog', { name: 'Schedules' });
    expect(await within(dlg).findByText(/View only/)).toBeTruthy();
    expect(within(dlg).queryByRole('button', { name: 'Add schedule' })).toBeNull();
  });

  it('opens from the address (the old /me/channels lands here) on the channel it names', async () => {
    answer({
      myChannels: [ch('TWITCH', 't1')],
      editorChannels: [ch('KICK', 'a1', ANA)],
      editorOf: [{ account: { id: 'ANA' }, permissions: ['CHANNELS'] }],
    });
    pageState.url = new URL('http://x/me/settings/dashboard?panel=settings&owner=ANA');
    render(Page);
    const dlg = await screen.findByRole('dialog', { name: 'Channel settings' });
    expect((within(dlg).getByRole('combobox', { name: 'Channel' }) as HTMLSelectElement).value).toBe('kick:a1');
    expect(String(replaceState.mock.calls[0][0])).toBe('http://x/me/settings/dashboard');
  });
});
