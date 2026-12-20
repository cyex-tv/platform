import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const person = (id: string) => ({ id, displayName: id, avatar: null });
const emote = (id: string, name: string, owner = 'uploader') => ({
  id, name, state: 'APPROVED', processing: 'READY', animated: false, tags: [], host: `https://cdn.example.test/${id}`, createdAt: '2026-11-01T12:00:00.000Z', channelCount: 0,
  visibility: 'PUBLIC', approvals: { publicListing: 'APPROVED', personalUse: 'APPROVED', listingRequested: true }, flags: { zeroWidth: false, private: false, wide: false },
  owner: person(owner), deleted: null, files: [{ name: '1x.webp', format: 'WEBP', scale: 1, width: 32, height: 32, size: 900, isStatic: false }],
});
const CHRISTMAS = { id: 'S1', key: 'christmas', name: 'Christmas', defaultStart: '12-01', defaultEnd: '12-26', moving: false, retired: false, years: [] };
const HALLOWEEN = { id: 'S2', key: 'halloween', name: 'Halloween', defaultStart: '10-17', defaultEnd: '11-01', moving: false, retired: false, years: [] };
const link = (o: Record<string, unknown>) => ({
  state: 'PENDING', season: CHRISTMAS, familyId: 'F1', similarity: 88, needsSecond: false, nearIdentical: false, source: 'SUGGESTION', creator: person('maker'), firstReviewer: null, firstReviewedAt: null,
  secondReviewer: null, decidedBy: null, decidedAt: null, reason: null, pulledAt: null, openReports: 0, versionListed: true, fileChanged: false, served: false,
  createdAt: '2026-12-08T10:00:00Z', queuedAt: '2026-12-08T10:00:00Z', ...o,
});

let LINKS: any[] = [];
const ORIGINAL = emote('O1', 'peepoHappy', 'oak');
function seed() {
  LINKS = [
    link({ id: 'L1', version: emote('V1', 'peepoSanta'), original: ORIGINAL, similarity: 88 }),
    link({ id: 'L2', version: emote('V2', 'peepoSnow'), original: ORIGINAL, similarity: 52, needsSecond: true, source: 'UPLOAD' }),
    link({ id: 'L3', version: emote('V3', 'peepoElf'), original: ORIGINAL, similarity: 38, needsSecond: true, firstReviewer: person('nora'), firstReviewedAt: '2026-12-09T08:00:00Z' }),
    link({ id: 'L4', version: emote('V4', 'peepoGhost'), original: ORIGINAL, season: HALLOWEEN, state: 'APPROVED', pulledAt: '2026-12-09T09:00:00Z', openReports: 1 }),
    link({ id: 'L5', version: emote('V5', 'peepoMine', 'ME'), original: ORIGINAL, similarity: 90 }),
  ];
}
const inSection = (s: string, l: any) =>
  s === 'PENDING' ? l.state === 'PENDING' && !l.firstReviewer : s === 'SECOND_APPROVAL' ? l.state === 'PENDING' && !!l.firstReviewer : s === 'REPORTED' ? l.state !== 'REJECTED' && (l.pulledAt || l.openReports) : l.state !== 'PENDING';
const byId = (id: string) => LINKS.find((l) => l.id === id);
let refuse: { op: string; code: string } | null = null;

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const nav = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/review/seasonal') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => {
  const real = await orig<typeof import('$lib/api')>();
  return {
    ...real,
    onSignedOut: () => () => {},
    gql: vi.fn(async (doc: unknown, vars: any) => {
      const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
      calls.push({ op, vars });
      if (refuse && refuse.op === op) throw new real.ApiError('Server words.', refuse.code);
      switch (op) {
        case 'SeasonalQueue': {
          const items = LINKS.filter((l) => inSection(vars.section, l));
          return { seasonalQueue: { items, total: items.length, page: 1, perPage: 50 } };
        }
        case 'SeasonalCounts':
          return { seasonalCounts: { pending: LINKS.filter((l) => inSection('PENDING', l)).length, secondApproval: LINKS.filter((l) => inSection('SECOND_APPROVAL', l)).length, reported: LINKS.filter((l) => inSection('REPORTED', l)).length } };
        case 'SeasonalLink': {
          const l = byId(vars.id);
          return { seasonalLink: { link: l, family: { id: 'F1', members: [ORIGINAL, emote('C1', 'peepoHappyHD')] }, reports: l.openReports ? [{ id: 'R1', reporter: person('rae'), reason: 'Not a Halloween version.', state: 'open', createdAt: '2026-12-09T09:00:00Z', resolvedAt: null }] : [], otherLinks: [] } };
        }
        case 'Seasons': return { seasons: [CHRISTMAS, HALLOWEEN] };
        case 'AccountProfile': return { accountProfile: { createdAt: new Date(Date.now() - 2 * 86_400_000).toISOString() } };
        case 'EmoteFamilySuggestions': return { emoteFamilySuggestions: [] };
        case 'ApproveSeasonalLink': {
          const l = byId(vars.id);
          if (l.needsSecond && !l.firstReviewer) Object.assign(l, { firstReviewer: person('ME'), firstReviewedAt: '2026-12-09T10:00:00Z' });
          else Object.assign(l, { state: 'APPROVED', secondReviewer: l.firstReviewer ? person('ME') : null, decidedBy: person('ME') });
          return { approveSeasonalLink: { ...l } };
        }
        case 'RejectSeasonalLink': {
          const l = byId(vars.id);
          Object.assign(l, { state: 'REJECTED', reason: vars.reason, pulledAt: null, openReports: 0 });
          return { rejectSeasonalLink: { ...l } };
        }
        case 'KeepSeasonalLink': {
          const l = byId(vars.id);
          Object.assign(l, { pulledAt: null, openReports: 0 });
          return { keepSeasonalLink: { ...l } };
        }
        case 'UpdateSeasonalLink': {
          const l = byId(vars.id);
          Object.assign(l, { season: vars.input.season === 'halloween' ? HALLOWEEN : l.season, firstReviewer: null });
          return { updateSeasonalLink: { ...l } };
        }
        default: return {};
      }
    }),
  };
});
const perms = vi.hoisted(() => ({ has: new Set<string>(['seasonal.review']) }));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', displayPlatform: 'TWITCH', identities: [{ platform: 'TWITCH', login: 'me', displayName: 'MeMod' }], permissions: [] } },
  can: (k: string) => perms.has.has(k),
}));

import { toasts } from '$lib/tool/notices.svelte';
import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op);
const lastToast = () => toasts.at(-1)?.text ?? '';
const bar = () => screen.getByRole('region', { name: /^Verdict for/ });

beforeEach(() => {
  seed();
  calls.length = 0;
  refuse = null;
  perms.has = new Set(['seasonal.review']);
  toasts.length = 0;
  nav.goto.mockReset();
  state.url = new URL('http://localhost/admin/review/seasonal');
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});
afterEach(cleanup);

describe('the seasonal queue', () => {
  it('shows the sections with their counts and the pending links, oldest first', async () => {
    render(Page);
    expect(await screen.findByRole('radio', { name: 'Pending 3' })).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'Second approval 1' })).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'Reported 1' })).toBeTruthy();
    const list = screen.getByRole('list', { name: 'Links' });
    expect(within(list).getAllByRole('button').map((b) => b.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
      expect.stringContaining('peepoSanta → peepoHappy'),
      expect.stringContaining('peepoSnow → peepoHappy'),
      expect.stringContaining('peepoMine → peepoHappy'),
    ]);
    expect(within(list).getByText('52%').className).toContain('warn');
    expect(screen.getByText('5 waiting')).toBeTruthy();
  });

  it('asks for the section in the address', async () => {
    state.url = new URL('http://localhost/admin/review/seasonal?section=second');
    render(Page);
    await screen.findByRole('button', { name: /peepoElf →/ });
    expect(sent('SeasonalQueue')[0].vars.section).toBe('SECOND_APPROVAL');
  });

  it('refuses without seasonal.review', () => {
    perms.has = new Set();
    render(Page);
    expect(screen.getByText('Access denied')).toBeTruthy();
    expect(sent('SeasonalQueue')).toHaveLength(0);
  });
});

describe('the focus view', () => {
  it('shows the pair, the score, the facts and the family', async () => {
    render(Page);
    await screen.findByRole('heading', { name: /peepoSanta as the Christmas version of peepoHappy/ });
    expect(screen.getByRole('meter', { name: '88% similar' })).toBeTruthy();
    expect(screen.getByText('Close match')).toBeTruthy();
    expect(screen.getByRole('button', { name: /^Approve link A$/ })).toBeTruthy();
    expect(await screen.findByText('peepoHappyHD')).toBeTruthy();
    expect(screen.getByText(/2 in family/)).toBeTruthy();
    await waitFor(() => expect(screen.getByText('Account age').nextElementSibling?.textContent).toMatch(/^\d+ days · new$/));
    // Dark and light compare.
    const compare = screen.getByRole('region', { name: /Original and version on dark chat/ });
    expect(compare.getAttribute('data-theme')).toBe('dark');
    await userEvent.setup().click(screen.getByRole('radio', { name: 'Light chat' }));
    expect(screen.getByRole('region', { name: /on light chat/ }).getAttribute('data-theme')).toBe('light');
  });

  it('approves a low score once ("1 of 2"), then it leaves Pending for a second moderator', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /peepoSnow → peepoHappy/ }));
    expect(await screen.findByText('Needs two moderators')).toBeTruthy();
    const approve = within(bar()).getByRole('button', { name: /Approve link \(1 of 2\)/ });
    await user.click(approve);
    await waitFor(() => expect(sent('ApproveSeasonalLink')[0]?.vars).toEqual({ id: 'L2' }));
    await waitFor(() => expect(lastToast()).toMatch(/Approved once/));
    expect(screen.queryByRole('button', { name: /peepoSnow →/ })).toBeNull();
    await waitFor(() => expect(screen.getByRole('radio', { name: 'Second approval 2' })).toBeTruthy());
  });

  it('shows who gave the first approval and completes it as "2 of 2"', async () => {
    state.url = new URL('http://localhost/admin/review/seasonal?section=second');
    const user = userEvent.setup();
    render(Page);
    expect(await screen.findByText(/Needs a second moderator\./)).toBeTruthy();
    expect(screen.getByText(/Your approval completes the link/)).toBeTruthy();
    await user.click(within(bar()).getByRole('button', { name: /Approve link \(2 of 2\)/ }));
    await waitFor(() => expect(lastToast()).toMatch(/^Link approved\. peepoElf is the Christmas version of peepoHappy/));
    expect(await screen.findByText('No link waits for a second moderator.')).toBeTruthy();
  });

  it('keeps the moderator who gave the first approval from giving the second', async () => {
    LINKS[2].firstReviewer = person('ME');
    state.url = new URL('http://localhost/admin/review/seasonal?section=second');
    render(Page);
    expect(await screen.findByText(/A different moderator has to give the second approval/)).toBeTruthy();
    const approve = within(bar()).getByRole('button', { name: /Approve link \(2 of 2\)/ }) as HTMLButtonElement;
    expect(approve.disabled).toBe(true);
    // The reason is written in the bar next to the button, not only in a tooltip.
    expect(within(bar()).getByText('You gave the first approval. A different moderator gives the second.').id).toBe(approve.getAttribute('aria-describedby'));
  });

  it('turns off the verdicts on your own link', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /peepoMine →/ }));
    // Said in the focus view and again next to the turned-off button.
    expect(await screen.findAllByText(/own its version, so another moderator reviews it/)).toHaveLength(2);
    expect((within(bar()).getByRole('button', { name: /Approve link/ }) as HTMLButtonElement).disabled).toBe(true);
    expect((within(bar()).getByRole('button', { name: /Reject link/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('says the API’s refusal in plain words', async () => {
    refuse = { op: 'ApproveSeasonalLink', code: 'version_not_listed' };
    const user = userEvent.setup();
    render(Page);
    await user.click(within(await screen.findByRole('region', { name: /^Verdict for/ })).getByRole('button', { name: /Approve link/ }));
    await waitFor(() => expect(lastToast()).toBe('The version emote isn’t listed yet. Approve its public listing first.'));
    expect(screen.getByRole('button', { name: /peepoSanta →/ })).toBeTruthy();
  });

  it('rejects with an optional reason, and the emote stays', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(within(await screen.findByRole('region', { name: /^Verdict for/ })).getByRole('button', { name: /Reject link/ }));
    const dialog = await screen.findByRole('dialog', { name: /Reject the link of peepoSanta/ });
    await user.type(within(dialog).getByRole('textbox'), 'Not the same character.');
    await user.click(within(dialog).getByRole('button', { name: /^Reject/ }));
    await waitFor(() => expect(sent('RejectSeasonalLink')[0]?.vars).toEqual({ id: 'L1', reason: 'Not the same character.' }));
    await waitFor(() => expect(lastToast()).toBe('Link rejected. peepoSanta stays a normal emote.'));
  });

  it('changes the season, which sends the link back to review', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(within(await screen.findByRole('region', { name: /^Verdict for/ })).getByRole('button', { name: 'Change' }));
    const dialog = await screen.findByRole('dialog', { name: 'Change link' });
    await waitFor(() => expect(within(dialog).getAllByRole('option').length).toBe(2));
    await user.selectOptions(within(dialog).getByRole('combobox', { name: 'Season' }), 'halloween');
    await user.click(within(dialog).getByRole('button', { name: 'Save and re-review' }));
    await waitFor(() => expect(sent('UpdateSeasonalLink')[0]?.vars).toEqual({ id: 'L1', input: { season: 'halloween', originalId: null } }));
    await waitFor(() => expect(lastToast()).toMatch(/back in review as the Halloween version/));
  });

  it('keeps or pulls a reported link and lists its reports', async () => {
    state.url = new URL('http://localhost/admin/review/seasonal?section=reported');
    const user = userEvent.setup();
    render(Page);
    expect(await screen.findByText('Not a Halloween version.')).toBeTruthy();
    expect(within(bar()).getByRole('button', { name: /Pull link/ })).toBeTruthy();
    expect(within(bar()).queryByRole('button', { name: /Approve link/ })).toBeNull();
    await user.click(within(bar()).getByRole('button', { name: /Keep link/ }));
    await waitFor(() => expect(lastToast()).toBe('Kept. peepoGhost shows on the emote page again.'));
    expect(await screen.findByText('No reported links.')).toBeTruthy();
  });
});

describe('the keys', () => {
  it('J and K move, A approves, R asks for a reason', async () => {
    render(Page);
    await screen.findByRole('heading', { name: /peepoSanta as the/ });
    await fireEvent.keyDown(window, { key: 'j' });
    expect(await screen.findByRole('heading', { name: /peepoSnow as the/ })).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'k' });
    expect(await screen.findByRole('heading', { name: /peepoSanta as the/ })).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'a' });
    await waitFor(() => expect(sent('ApproveSeasonalLink')[0]?.vars).toEqual({ id: 'L1' }));
    expect(await screen.findByRole('heading', { name: /peepoSnow as the/ })).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'r' });
    expect(await screen.findByRole('dialog', { name: /Reject the link of peepoSnow/ })).toBeTruthy();
  });

  it('A does nothing where Approve is off', async () => {
    LINKS = [LINKS[4]];
    render(Page);
    await screen.findByRole('heading', { name: /peepoMine as the/ });
    await fireEvent.keyDown(window, { key: 'a' });
    expect(sent('ApproveSeasonalLink')).toHaveLength(0);
  });

  it('A keeps a reported link', async () => {
    state.url = new URL('http://localhost/admin/review/seasonal?section=reported');
    render(Page);
    await screen.findByRole('heading', { name: /peepoGhost as the/ });
    await fireEvent.keyDown(window, { key: 'a' });
    await waitFor(() => expect(sent('KeepSeasonalLink')[0]?.vars).toEqual({ id: 'L4' }));
  });
});
