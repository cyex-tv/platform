// The emote page's Seasonal tab (ADR 0063): the approved versions by season, the "Christmas
// version of X" line on a version's page, "Suggest a seasonal version" for accounts the API allows
// (off with the reason otherwise, a sign-in link signed out), the suggest dialog and reporting a
// version (hidden at once, so its tile goes).
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import EmoteView from './EmoteView.svelte';
import SeasonalTab from './SeasonalTab.svelte';
import type { PageEmote } from './emote-page';
import type { EmoteSeasonal } from './seasonal.svelte';

const { gql, notify, here, state } = vi.hoisted(() => ({
  gql: vi.fn(),
  notify: vi.fn(),
  here: { url: new URL('http://x/emotes/O1?tab=seasonal') },
  state: { permit: null as unknown, suggest: null as null | ((v: unknown) => unknown), report: null as null | ((v: unknown) => unknown), found: [] as unknown[] },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: (...a: unknown[]) => gql(...a),
  gqlPublic: (...a: unknown[]) => gql(...a),
  fetchWith: (signal: AbortSignal) => ({ signal }),
  onSignedOut: () => () => {},
}));
vi.mock('$lib/tool/notices.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/notices.svelte')>()), notify: (...a: unknown[]) => notify(...a) }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: here }));
HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};
HTMLDialogElement.prototype.close = function () {
  if (!this.hasAttribute('open')) return;
  this.removeAttribute('open');
  this.dispatchEvent(new Event('close'));
};

const em = (id: string, name: string, extra: Record<string, unknown> = {}) =>
  ({
    id, name, state: 'APPROVED', processing: 'READY', animated: false, tags: [], host: `https://cdn.example.test/${id}`,
    createdAt: '2026-01-01T00:00:00.000Z', channelCount: 3, visibility: 'PUBLIC',
    approvals: { publicListing: 'APPROVED', personalUse: 'APPROVED', listingRequested: true },
    flags: { zeroWidth: false, private: false, wide: false }, owner: { id: `A-${id}`, displayName: `owner_${id}`, avatar: null }, deleted: null,
    files: [1, 2, 3, 4].map((s) => ({ name: `${s}x.webp`, format: 'WEBP', scale: s, width: 32 * s, height: 32 * s, size: 900, isStatic: false })),
    ...extra,
  }) as unknown as PageEmote;
const season = (id: string, key: string, name: string) => ({ id, key, name, defaultStart: key === 'christmas' ? '12-01' : '10-17', defaultEnd: key === 'christmas' ? '12-26' : '11-01', moving: false, retired: false, years: [] });
const XMAS = season('S1', 'christmas', 'Christmas');
const HALLOWEEN = season('S2', 'halloween', 'Halloween');
const original = em('O1', 'peepoHappy');
const data = (): EmoteSeasonal =>
  ({ versions: [{ linkId: 'L1', season: XMAS, emote: em('V1', 'peepoSanta') }, { linkId: 'L2', season: XMAS, emote: em('V2', 'peepoElf') }], versionOf: [] }) as unknown as EmoteSeasonal;
const allowed = { allowed: true, code: null, message: null, reviewer: false, allowedFrom: null };
const signIn = () => {
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
};

beforeEach(() => {
  gql.mockReset();
  notify.mockReset();
  state.permit = allowed;
  state.suggest = null;
  state.report = null;
  state.found = [em('V9', 'peepoSnow')];
  gql.mockImplementation(async (doc: unknown, v: unknown) => {
    const q = JSON.stringify(doc);
    if (q.includes('seasonalPermit')) return { seasonalPermit: state.permit };
    if (q.includes('suggestSeasonalVersion')) return state.suggest ? state.suggest(v) : { suggestSeasonalVersion: { id: 'L9', state: 'PENDING' } };
    if (q.includes('reportSeasonalLink')) return state.report ? state.report(v) : { reportSeasonalLink: true };
    if (q.includes('seasons(')) return { seasons: [HALLOWEEN, XMAS] };
    if (q.includes('quickSearch')) return { quickSearch: { emotes: state.found, users: [] } };
    return new Promise(() => {});
  });
  session.me = null;
  session.ended = false;
});
afterEach(() => {
  cleanup();
  session.me = null;
});

const tab = (props: { emote?: PageEmote; data?: EmoteSeasonal | null } = {}) => render(SeasonalTab, { emote: props.emote ?? original, data: props.data === undefined ? data() : props.data });

describe('the Seasonal tab on the emote page', () => {
  it('is a tab with the number of versions, for listed emotes only', () => {
    here.url = new URL('http://x/emotes/O1?tab=seasonal');
    render(EmoteView, { emote: original, more: [], channels: [], channelCount: 0, back: { href: '/search', label: 'All emotes', back: false }, seasonal: data() });
    const t = screen.getByRole('tab', { name: /Seasonal/ });
    expect(t.getAttribute('aria-selected')).toBe('true');
    expect(t.textContent).toMatch(/2$/);
    expect(screen.getByTestId('seasonal-tab')).toBeTruthy();
    cleanup();
    render(EmoteView, { emote: em('P1', 'mine', { flags: { zeroWidth: false, private: true, wide: false } }), more: [], channels: [], channelCount: 0, back: { href: '/search', label: 'All emotes', back: false } });
    expect(screen.queryByRole('tab', { name: /Seasonal/ })).toBeNull();
  });

  it('says on a version’s page which emote it is a version of, with a link', () => {
    here.url = new URL('http://x/emotes/V1');
    const seasonal = { versions: [], versionOf: [{ linkId: 'L1', season: XMAS, emote: original }] } as unknown as EmoteSeasonal;
    render(EmoteView, { emote: em('V1', 'peepoSanta'), more: [], channels: [], channelCount: 0, back: { href: '/search', label: 'All emotes', back: false }, seasonal });
    const line = screen.getByTestId('version-of');
    expect(line.textContent).toMatch(/Christmas version of\s*peepoHappy/);
    expect(within(line).getByRole('link', { name: 'peepoHappy' }).getAttribute('href')).toBe('/emotes/O1');
  });

  it('lists the versions by season, with every season that takes links', async () => {
    tab();
    await waitFor(() => expect(screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent)).toEqual(['Halloween', 'Christmas']));
    expect(screen.getByText('No Halloween version yet.')).toBeTruthy();
    const tiles = screen.getAllByTestId('seasonal-tile');
    expect(tiles.map((t) => within(t).getAllByRole('link')[0].getAttribute('href'))).toEqual(['/emotes/V1', '/emotes/V2']);
    expect(tiles[0].textContent).toMatch(/peepoSanta\s*by owner_V1/);
    expect(screen.getByText(/2 versions · 12\/01 to 12\/26/)).toBeTruthy();
  });

  it('shows what a version is a version of in its own tab', () => {
    tab({ emote: em('V1', 'peepoSanta'), data: { versions: [], versionOf: [{ linkId: 'L1', season: XMAS, emote: original }] } as unknown as EmoteSeasonal });
    expect(screen.getByRole('heading', { name: 'Version of' })).toBeTruthy();
    expect(screen.getByRole('link', { name: /peepoHappy, the emote this is the Christmas version of/ }).getAttribute('href')).toBe('/emotes/O1');
  });
});

describe('Suggest a seasonal version', () => {
  it('signed out, is a link to sign in', () => {
    tab();
    expect(screen.getByRole('link', { name: /Sign in to suggest a version/ }).getAttribute('href')).toMatch(/^\/signin\?back=/);
    expect(screen.queryByRole('button', { name: /Suggest a seasonal version/ })).toBeNull();
  });

  it('is off with the API’s reason when the account may not suggest', async () => {
    signIn();
    state.permit = { allowed: false, code: 'account_too_new', message: 'Accounts can suggest seasonal versions once they are 14 days old.', reviewer: false, allowedFrom: '2026-12-14T12:00:00.000Z' };
    tab();
    const why = await screen.findByTestId('permit-reason');
    expect(why.textContent).toBe('Accounts can suggest seasonal versions once they are 14 days old. You can from 2026/12/14.');
    const btn = screen.getByRole('button', { name: /Suggest a seasonal version/ }) as HTMLButtonElement;
    expect(btn.disabled).toBe(true);
    expect(btn.getAttribute('aria-describedby')).toBe(why.id);
  });

  it('sends the season and the picked version for review', async () => {
    signIn();
    const user = userEvent.setup();
    tab();
    const btn = screen.getByRole('button', { name: /Suggest a seasonal version/ }) as HTMLButtonElement;
    await waitFor(() => expect(btn.disabled).toBe(false));
    await user.click(btn);
    const dlg = screen.getByRole('dialog', { name: 'Suggest a seasonal version' });
    expect(within(dlg).getByRole('group', { name: 'Original' }).textContent).toMatch(/peepoHappy/);
    expect([...(within(dlg).getByRole('combobox', { name: 'Season' }) as HTMLSelectElement).options].map((o) => o.value)).toEqual(['halloween', 'christmas']);
    await user.selectOptions(within(dlg).getByRole('combobox', { name: 'Season' }), 'christmas');
    await user.type(within(dlg).getByRole('combobox', { name: 'Seasonal version' }), 'peepo');
    await user.click(await within(dlg).findByRole('option', { name: /peepoSnow/ }));
    await user.click(within(dlg).getByRole('button', { name: 'Send for review' }));
    await waitFor(() => expect(notify).toHaveBeenCalled());
    const call = gql.mock.calls.find((c) => JSON.stringify(c[0]).includes('suggestSeasonalVersion'));
    expect(call?.[1]).toEqual({ input: { season: 'christmas', versionId: 'V9', originalId: 'O1' } });
    expect(String(notify.mock.calls[0][0])).toMatch(/Sent for review\..*peepoSnow.* shows up as the Christmas version of .*peepoHappy/);
    expect(dlg.hasAttribute('open')).toBe(false);
  });

  it('asks for the version, and says the API’s refusal', async () => {
    signIn();
    state.suggest = () => {
      throw new ApiError('That emote is already a version for this season, or waiting for review as one.', 'link_exists');
    };
    const user = userEvent.setup();
    tab();
    const btn = screen.getByRole('button', { name: /Suggest a seasonal version/ }) as HTMLButtonElement;
    await waitFor(() => expect(btn.disabled).toBe(false));
    await user.click(btn);
    const dlg = screen.getByRole('dialog', { name: 'Suggest a seasonal version' });
    await user.click(within(dlg).getByRole('button', { name: 'Send for review' }));
    expect(within(dlg).getByRole('alert').textContent).toBe('Pick the emote that is the seasonal version.');
    await user.type(within(dlg).getByRole('combobox', { name: 'Seasonal version' }), 'peepo');
    await user.click(await within(dlg).findByRole('option', { name: /peepoSnow/ }));
    await user.click(within(dlg).getByRole('button', { name: 'Send for review' }));
    expect((await within(dlg).findByRole('alert')).textContent).toBe('That emote is already a version for this season, or waiting for review as one.');
    expect(dlg.hasAttribute('open')).toBe(true);
  });

  it('says "Emote in review" when the picked version isn’t approved yet', async () => {
    signIn();
    state.found = [em('V8', 'peepoWait', { state: 'PENDING', approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: true } })];
    const user = userEvent.setup();
    tab();
    const btn = screen.getByRole('button', { name: /Suggest a seasonal version/ }) as HTMLButtonElement;
    await waitFor(() => expect(btn.disabled).toBe(false));
    await user.click(btn);
    const dlg = screen.getByRole('dialog', { name: 'Suggest a seasonal version' });
    await user.type(within(dlg).getByRole('combobox', { name: 'Seasonal version' }), 'peepo');
    await user.click(await within(dlg).findByRole('option', { name: /peepoWait/ }));
    expect(within(dlg).getByTestId('emote-in-review').textContent).toMatch(/Emote in review.*peepoWait isn’t approved yet/);
    await user.click(within(dlg).getByRole('button', { name: 'Send for review' }));
    await waitFor(() => expect(notify).toHaveBeenCalled());
    expect(String(notify.mock.calls[0][0])).toMatch(/still in review itself/);
  });
});

describe('Reporting a seasonal version', () => {
  it('sends the reason for that link and hides its tile once the form closes', async () => {
    signIn();
    const user = userEvent.setup();
    tab();
    await user.click(screen.getByRole('button', { name: 'Report peepoSanta' }));
    const dlg = screen.getByRole('dialog', { name: 'Report a seasonal version' });
    await user.type(within(dlg).getByRole('textbox', { name: /What’s wrong with peepoSanta as a seasonal version/ }), 'Not the same character.');
    await user.click(within(dlg).getByRole('button', { name: 'Send report' }));
    expect(await within(dlg).findByText('Report sent.', { selector: '.head' })).toBeTruthy();
    expect(dlg.textContent).toMatch(/hidden from this page until a moderator reviews the report/);
    const call = gql.mock.calls.find((c) => JSON.stringify(c[0]).includes('reportSeasonalLink'));
    expect(call?.[1]).toEqual({ id: 'L1', reason: 'Not the same character.' });
    (dlg as HTMLDialogElement).close();
    await waitFor(() => expect(screen.getAllByTestId('seasonal-tile')).toHaveLength(1));
    expect(screen.queryByText('peepoSanta')).toBeNull();
  });

  it('reads an earlier report as already reported', async () => {
    signIn();
    state.report = () => {
      throw new ApiError('You’ve already reported this seasonal version. A moderator will review it.', 'already_reported');
    };
    const user = userEvent.setup();
    tab();
    await user.click(screen.getByRole('button', { name: 'Report peepoElf' }));
    const dlg = screen.getByRole('dialog', { name: 'Report a seasonal version' });
    await user.type(within(dlg).getByRole('textbox'), 'Again.');
    await user.click(within(dlg).getByRole('button', { name: 'Send report' }));
    expect(await within(dlg).findByText('Already reported.', { selector: '.head' })).toBeTruthy();
    expect(dlg.textContent).toMatch(/earlier report on this seasonal version/);
  });

  it('signed out, offers sign-in instead of the form', async () => {
    const user = userEvent.setup();
    tab();
    await user.click(screen.getByRole('button', { name: 'Report peepoSanta' }));
    const dlg = screen.getByRole('dialog', { name: 'Report a seasonal version' });
    expect(within(dlg).getByText('Sign in to report this seasonal version.')).toBeTruthy();
    expect(within(dlg).queryByRole('textbox')).toBeNull();
  });
});
