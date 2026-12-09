import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

process.env.TZ = 'Europe/Berlin';

const calls: { op: string; vars: any }[] = [];
const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }] };
const badge = (id: string, name: string) => ({ id, name, tooltip: name, requiresSubscription: false, image: IMAGE });
const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });
const BADGES = [badge('B1', 'Early'), badge('B2', 'Helper'), badge('B3', 'Frost')];
const PAINTS = [paint('P1', 'Sunset')];
const item = (kind: 'BADGE' | 'PAINT', id: string, hiddenInHub = false) => ({ kind, id, hiddenInHub, name: kind === 'BADGE' ? BADGES.find((b) => b.id === id)!.name : PAINTS.find((p) => p.id === id)!.name, badge: kind === 'BADGE' ? BADGES.find((b) => b.id === id) : null, paint: kind === 'PAINT' ? PAINTS.find((p) => p.id === id) : null });
const reward = (o: Record<string, unknown>) => ({ note: null, launchAt: null, launchedAt: null, holders: 0, waiting: 0, createdAt: '2026-12-01T09:00:00Z', updatedAt: '2026-12-01T09:00:00Z', ...o });
const run = (o: Record<string, unknown>) => ({ trigger: 'SCHEDULE', state: 'DONE', rewardId: null, requestedBy: null, launched: 0, given: 0, accounts: 0, error: null, createdAt: '2026-12-03T10:00:00Z', startedAt: '2026-12-03T10:00:01Z', finishedAt: '2026-12-03T10:00:06Z', ...o });

let board: any;
const makeBoard = (over: Record<string, unknown> = {}) => ({
  rewards: [
    reward({ id: 'R0', minMonths: 0, state: 'LIVE', launchedAt: '2026-12-03T10:00:00Z', holders: 1234, waiting: 57, items: [item('BADGE', 'B1', true), item('PAINT', 'P1')] }),
    reward({ id: 'R1', minMonths: 1, state: 'LIVE', launchedAt: '2026-12-03T10:00:00Z', holders: 900, items: [item('BADGE', 'B2')] }),
    reward({ id: 'R6', minMonths: 6, state: 'SCHEDULED', launchAt: '2026-12-24T11:00:00Z', items: [item('BADGE', 'B3')] }),
    reward({ id: 'R12', minMonths: 12, state: 'DRAFT', items: [] }),
  ],
  subscribers: 1234,
  waiting: 57,
  nextRunAt: '2026-12-03T11:00:00Z',
  openRun: null,
  runs: [run({ id: 'U1', given: 42, accounts: 31 })],
  ...over,
});

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const held = vi.hoisted(() => ({ drop: [] as string[] }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/cosmetics/subscribers') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({
  forgetCatalog: () => {},
  loadCatalog: async () => ({ badges: new Map(BADGES.map((b) => [b.id, b])), paints: new Map(PAINTS.map((p) => [p.id, p])) }),
}));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'SubscriberRewards': return { subscriberRewards: board };
      case 'SubscriberRewardPreview': return { subscriberRewardPreview: { accounts: 1234, cosmetics: vars.items.length } };
      case 'CreateSubscriberReward': return { createSubscriberReward: reward({ id: 'NEW', minMonths: vars.input.minMonths, state: 'DRAFT', items: [] }) };
      case 'SetSubscriberRewardItemHidden': return { setSubscriberRewardItemHidden: reward({ id: vars.rewardId, minMonths: 0, state: 'LIVE', items: [] }) };
      case 'RunSubscriberRewards': return { runSubscriberRewards: run({ id: 'U2', state: 'RUNNING' }) };
      case 'PushSubscriberReward': return { pushSubscriberReward: run({ id: 'U3', state: 'RUNNING', trigger: 'PUSH' }) };
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: ['cosmetics.subscriber_rewards', 'cosmetics.subscriber_run', 'audit.view'] } },
  can: (p: string) => !held.drop.includes(p),
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
  board = makeBoard();
  held.drop = [];
  state.url = new URL('http://localhost/admin/cosmetics/subscribers');
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
  Element.prototype.scrollIntoView = vi.fn();
  window.matchMedia ??= ((q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false })) as any;
});

describe('the ladder', () => {
  it('lists the steps by months with their state and counts', async () => {
    render(Page);
    await screen.findByText('Every subscriber', { selector: 'h3' });
    expect(screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent)).toEqual(['Every subscriber', '1 month', '6 months', '12 months']);
    expect(screen.getAllByText('Live since 2026/12/03')).toHaveLength(2);
    expect(screen.getByText('Launches 2026/12/24 12:00')).toBeTruthy();
    expect(within(screen.getByRole('article', { name: '12 months' })).getByText('Draft')).toBeTruthy();
    const first = screen.getByRole('article', { name: 'Every subscriber' });
    expect(within(first).getByText('1.234')).toBeTruthy();
    expect(within(first).getByText(/have it/)).toBeTruthy();
    expect(within(first).getByText('57')).toBeTruthy();
    // Chips link to the editors.
    expect(within(first).getByRole('link', { name: /Early/ }).getAttribute('href')).toBe('/admin/cosmetics/badges?badge=B1');
    expect(within(first).getByRole('link', { name: /Sunset/ }).getAttribute('href')).toBe('/admin/cosmetics/paints?paint=P1');
  });

  it('marks an item kept out of This month’s cosmetics and toggles it', async () => {
    render(Page);
    const first = await screen.findByRole('article', { name: 'Every subscriber' });
    // Early is hidden: marked, with the button that shows it again; Sunset is shown, with the one that hides it.
    expect(within(first).getByText('Hidden')).toBeTruthy();
    const show = within(first).getByRole('button', { name: /^Show in This month’s cosmetics/ });
    expect(show.getAttribute('aria-pressed')).toBe('true');
    const hide = within(first).getByRole('button', { name: /^Hide from This month’s cosmetics/ });
    expect(hide.getAttribute('aria-pressed')).toBe('false');
    const user = userEvent.setup();
    await user.click(hide);
    await waitFor(() => expect(sent('SetSubscriberRewardItemHidden')).toEqual({ rewardId: 'R0', kind: 'PAINT', cosmeticId: 'P1', hidden: true }));
    await user.click(show);
    await waitFor(() => expect(sent('SetSubscriberRewardItemHidden')).toEqual({ rewardId: 'R0', kind: 'BADGE', cosmeticId: 'B1', hidden: false }));
  });

  it('shows the summary strip with the next run in Berlin time', async () => {
    render(Page);
    const strip = await screen.findByRole('region', { name: 'Summary' });
    expect(strip.textContent).toContain('Next run');
    expect(strip.textContent).toContain('12:00');
    expect(strip.textContent).toContain('gave 42 cosmetics to 31 accounts');
    expect(strip.textContent).toContain('57 waiting');
  });

  it('shows the first-time lines and New step when there are no steps', async () => {
    board = makeBoard({ rewards: [], waiting: 0 });
    render(Page);
    expect(await screen.findByText(/Create the badge or paint with its own tool/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Badges' }).getAttribute('href')).toBe('/admin/cosmetics/badges');
    expect(screen.getByRole('link', { name: 'Paints' }).getAttribute('href')).toBe('/admin/cosmetics/paints');
  });

  it('marks the step in ?step=', async () => {
    state.url = new URL('http://localhost/admin/cosmetics/subscribers?step=R6');
    render(Page);
    await waitFor(() => expect(screen.getByRole('article', { name: '6 months' }).classList.contains('marked')).toBe(true));
    expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
  });
});

describe('Run now', () => {
  it('asks first, then runs', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /Run now/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Run now' });
    expect(sent('RunSubscriberRewards')).toBeUndefined();
    await user.click(within(dialog).getByRole('button', { name: 'Run now' }));
    await waitFor(() => expect(sent('RunSubscriberRewards')).toBeTruthy());
  });

  it('is disabled and says Running… while a run is open', async () => {
    board = makeBoard({ openRun: run({ id: 'U9', state: 'RUNNING', finishedAt: null }) });
    render(Page);
    const button = await screen.findByRole('button', { name: /Running…/ });
    expect(button.getAttribute('aria-disabled')).toBe('true');
    const push = screen.getAllByRole('button', { name: /^Push now/ })[0];
    expect(push.getAttribute('aria-disabled')).toBe('true');
  });
});

describe('Push now', () => {
  it('names the count in the words and says a draft is launched too', async () => {
    const user = userEvent.setup();
    render(Page);
    const live = await screen.findByRole('article', { name: 'Every subscriber' });
    await user.click(within(live).getByRole('button', { name: /^Push now/ }));
    expect(await screen.findByText(/Give 2 cosmetics to 57 subscribers now/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    const sched = screen.getByRole('article', { name: '6 months' });
    await user.click(within(sched).getByRole('button', { name: /^Push now/ }));
    // A step that isn't live yet: the count comes from the preview (months and cosmetics).
    expect(await screen.findByText(/Give 1 cosmetic to 1\.234 subscribers now\. This also launches the step/)).toBeTruthy();
    expect(sent('SubscriberRewardPreview')).toEqual({ minMonths: 6, items: [{ kind: 'BADGE', id: 'B3' }] });
    await user.click(within(await screen.findByRole('dialog', { name: 'Push 6 months' })).getByRole('button', { name: /^Push now/ }));
    await waitFor(() => expect(sent('PushSubscriberReward')).toEqual({ id: 'R6' }));
  });
});

describe('Delete', () => {
  it('asks in a bubble, then deletes without a reload', async () => {
    const user = userEvent.setup();
    render(Page);
    const card = await screen.findByRole('article', { name: '1 month' });
    await user.click(within(card).getByRole('button', { name: /^Delete/ }));
    expect(sent('DeleteSubscriberReward')).toBeUndefined();
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: /^Delete/ }));
    await waitFor(() => expect(sent('DeleteSubscriberReward')).toEqual({ id: 'R1' }));
  });
});

describe('permissions', () => {
  it('hides what the missing permission would do', async () => {
    held.drop = ['cosmetics.subscriber_run'];
    const { unmount } = render(Page);
    await screen.findByRole('article', { name: '1 month' });
    expect(screen.queryByRole('button', { name: /Run now/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Push now/ })).toBeNull();
    expect(screen.getAllByRole('button', { name: /^Edit/ }).length).toBeGreaterThan(0);
    unmount();
    held.drop = ['cosmetics.subscriber_rewards'];
    render(Page);
    await screen.findByRole('article', { name: '1 month' });
    expect(screen.queryByRole('button', { name: /New step/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Edit/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /This month’s cosmetics/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Delete/ })).toBeNull();
    // Live steps can be pushed; the draft and the scheduled one can't (that launches them).
    expect(screen.getAllByRole('button', { name: /^Push now/ })).toHaveLength(2);
    expect(screen.getByRole('button', { name: /Run now/ })).toBeTruthy();
  });
});

describe('the step dialog', () => {
  it('disables the quick picks that exist and fills the field from the others', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click((await screen.findAllByRole('button', { name: /New step/ }))[0]);
    const dialog = await screen.findByRole('dialog', { name: 'New step' });
    const picks = within(dialog).getByRole('group', { name: 'Quick picks' });
    // A new step ends at the end of the month by default, so every number is free; with no end the existing ones are taken.
    expect((within(picks).getByRole('button', { name: '1' }) as HTMLButtonElement).disabled).toBe(false);
    await user.click(within(dialog).getByRole('radio', { name: 'No end' }));
    expect((within(picks).getByRole('button', { name: /^1\s*exists/ }) as HTMLButtonElement).disabled).toBe(true);
    expect((within(picks).getByRole('button', { name: /^6\s*exists/ }) as HTMLButtonElement).disabled).toBe(true);
    expect((within(picks).getByRole('button', { name: /^12\s*exists/ }) as HTMLButtonElement).disabled).toBe(true);
    const three = within(picks).getByRole('button', { name: '3' }) as HTMLButtonElement;
    expect(three.disabled).toBe(false);
    await user.click(three);
    expect((within(dialog).getByLabelText('Months of subscription') as HTMLInputElement).value).toBe('3');
    expect(within(dialog).getByText(/A month is 30 days of subscription in total/)).toBeTruthy();
    expect(within(dialog).getByText(/The 1 month step is given when someone subscribes/)).toBeTruthy();
  });

  it('shows a cosmetic that another step gives as not selectable in the picker', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click((await screen.findAllByRole('button', { name: /New step/ }))[0]);
    const dialog = await screen.findByRole('dialog', { name: 'New step' });
    await user.click(within(dialog).getByRole('button', { name: /Pick cosmetics/ }));
    const picker = await screen.findByRole('dialog', { name: 'Pick cosmetics' });
    const helper = await within(picker).findByRole('button', { name: /Helper/ });
    expect(helper.getAttribute('aria-disabled')).toBe('true');
    expect(helper.textContent).toContain('In the 1 month reward');
    await user.click(helper);
    expect(within(picker).getByText('0 selected')).toBeTruthy();
    // A free one picks, with a check.
    const free = within(picker).getAllByRole('button', { name: /Early|Frost/ }).filter((b) => b.getAttribute('aria-disabled') !== 'true');
    expect(free).toHaveLength(0);
  });

  it('adds a step from a free cosmetic and sends it as a draft', async () => {
    const user = userEvent.setup();
    board = makeBoard({ rewards: [reward({ id: 'R0', minMonths: 0, state: 'LIVE', launchedAt: '2026-12-03T10:00:00Z', items: [item('BADGE', 'B1')] })] });
    render(Page);
    await user.click((await screen.findAllByRole('button', { name: /New step/ }))[0]);
    const dialog = await screen.findByRole('dialog', { name: 'New step' });
    await user.type(within(dialog).getByLabelText('Months of subscription'), '3');
    await user.click(within(dialog).getByRole('button', { name: /Pick cosmetics/ }));
    const picker = await screen.findByRole('dialog', { name: 'Pick cosmetics' });
    await user.click(await within(picker).findByRole('button', { name: /Helper/ }));
    expect(within(picker).getByText('1 selected')).toBeTruthy();
    await user.click(within(picker).getByRole('button', { name: 'Done' }));
    expect(within(dialog).getByText('Draft: gives nothing until launched')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Create step' }));
    await waitFor(() => expect(sent('CreateSubscriberReward')).toBeTruthy());
    expect(sent('CreateSubscriberReward').input).toMatchObject({ minMonths: 3, launch: 'DRAFT', launchAt: null, items: [{ kind: 'BADGE', id: 'B2' }] });
  });
});
