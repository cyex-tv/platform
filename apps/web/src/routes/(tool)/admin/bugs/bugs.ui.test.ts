// The bug report queue (ADR 0062): the list with its tabs and counts, a report opening in the
// inspector (?bug=), the manage controls only with bugs.manage, and a change sent as one update and
// replaced by the answer.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const acct = (id: string, name: string) => ({ id, displayName: name, avatar: null });
const bug = (o: Record<string, unknown>) => ({
  id: 'B1', summary: 'Grid jumps', details: 'It jumps\nwhen I scroll.', page: '/emotes/1?tab=activity', client: 'Chrome 131 · Windows · 1920×1080 · dark · mouse',
  status: 'OPEN', priority: null, reporter: acct('R1', 'pixelmoth'), assignee: null, createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z', doneAt: null, ...o,
});
let BUGS: ReturnType<typeof bug>[] = [];
const COUNTS = { open: 12, inProgress: 3, done: 1234, closed: 0, mine: 2 };
const PEOPLE = [acct('ME', 'lumen_fox'), acct('S2', 'nora_byte')];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const nav = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/bugs') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
const answer = vi.hoisted(() => ({ update: null as ((vars: any) => unknown) | null }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'BugReports': return { bugReports: { items: BUGS, total: BUGS.length, page: 1, perPage: 30 } };
      case 'BugReport': return { bugReport: BUGS.find((b) => b.id === vars.id) ?? null };
      case 'BugReportCounts': return { bugReportCounts: COUNTS };
      case 'BugAssignees': return { bugAssignees: PEOPLE };
      case 'UpdateBugReport': return { updateBugReport: answer.update!(vars) };
      default: return {};
    }
  }),
}));
const perms = vi.hoisted(() => ({ has: new Set<string>() }));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: [] } },
  can: (k: string) => perms.has.has(k),
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;
// The two filters are in the toolbar; the manage controls (same names) are in the inspector, after the list.
const filter = (name: string) => screen.getAllByRole('combobox', { name })[0] as HTMLSelectElement;
const select = (name: string) => within(screen.getByRole('complementary', { name: 'Bug report' })).getByRole('combobox', { name }) as HTMLSelectElement;

beforeEach(() => {
  perms.has = new Set(['bugs.view', 'bugs.manage']);
  calls.length = 0;
  nav.goto.mockReset();
  state.url = new URL('http://localhost/admin/bugs');
  BUGS = [
    bug({}),
    bug({ id: 'B2', summary: 'Cannot sign in with Kick', priority: 'CRITICAL', assignee: acct('ME', 'lumen_fox'), status: 'IN_PROGRESS', reporter: acct('R2', 'quietoak') }),
    bug({ id: 'B3', summary: 'W'.repeat(120), details: '', priority: 'LOW', reporter: null }),
  ];
  // The API's answer, and the list it keeps: a change is in the next read too.
  answer.update = (vars) => {
    const b = BUGS.find((x) => x.id === vars.id)!;
    return Object.assign(b, {
      ...(vars.input.status ? { status: vars.input.status } : {}),
      ...(vars.input.priority ? { priority: vars.input.priority } : {}),
      ...(vars.input.clearPriority ? { priority: null } : {}),
      ...(vars.input.assigneeId ? { assignee: PEOPLE.find((p) => p.id === vars.input.assigneeId)! } : {}),
      ...(vars.input.unassign ? { assignee: null } : {}),
      updatedAt: '2026-12-08T12:00:00Z',
    });
  };
});

describe('the bug report list', () => {
  it('asks for the open tab, newest first, and shows each report with who sent it and its priority', async () => {
    render(Page);
    await screen.findByText('Grid jumps');
    expect(sent('BugReports')).toEqual({ page: 1, perPage: 30, filter: { statuses: ['OPEN'], priority: null, assignee: null } });
    const rows = screen.getAllByRole('button', { name: /Grid jumps|Cannot sign in|WWWW/ });
    expect(rows).toHaveLength(3);
    expect(within(rows[0]).getByText('pixelmoth')).toBeTruthy();
    expect(within(rows[1]).getByText('Critical')).toBeTruthy();
    expect(within(rows[1]).getByText('Assigned to lumen_fox')).toBeTruthy();
    expect(within(rows[2]).getByText('Deleted account')).toBeTruthy();
    expect(screen.getByText('3 reports')).toBeTruthy();
  });

  it('puts each status’s count on its tab, and a tab pick changes the address', async () => {
    render(Page);
    await screen.findByText('Grid jumps');
    await screen.findByRole('radio', { name: /^Open 12/ });
    expect(screen.getByRole('radio', { name: /^Done 1\.234/ })).toBeTruthy();
    await fireEvent.click(screen.getByRole('radio', { name: /^In progress/ }));
    expect(nav.goto.mock.calls.at(-1)![0]).toBe('?status=in_progress');
  });

  it('reads the tab, the priority and the assignee from the address', async () => {
    state.url = new URL('http://localhost/admin/bugs?status=done&priority=high&assignee=me&page=2');
    render(Page);
    await screen.findByText('Grid jumps');
    expect(sent('BugReports')).toEqual({ page: 2, perPage: 30, filter: { statuses: ['DONE'], priority: 'HIGH', assignee: 'me' } });
    expect(filter('Priority').value).toBe('HIGH');
    expect(filter('Assignee').value).toBe('me');
  });

  it('filters by priority and by assignee through the address, back to the first page', async () => {
    state.url = new URL('http://localhost/admin/bugs?page=3&bug=B1');
    render(Page);
    await screen.findByRole('heading', { name: 'Grid jumps' });
    await fireEvent.change(filter('Priority'), { target: { value: 'HIGH' } });
    expect(nav.goto.mock.calls.at(-1)![0]).toBe('?priority=HIGH');
    await fireEvent.change(filter('Assignee'), { target: { value: 'none' } });
    expect(nav.goto.mock.calls.at(-1)![0]).toBe('?assignee=none');
  });

  it('lists the assignable accounts in the assignee filter for staff who manage', async () => {
    render(Page);
    await screen.findByText('Grid jumps');
    const names = [...filter('Assignee').options].map((o) => o.textContent);
    expect(names).toEqual(['Anyone', 'Assigned to me', 'Unassigned', 'nora_byte']);
  });

  it('says so when nothing matches', async () => {
    BUGS = [];
    state.url = new URL('http://localhost/admin/bugs?priority=low');
    render(Page);
    expect(await screen.findByText('No bug reports match.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
    expect(nav.goto.mock.calls.at(-1)![0]).toBe('/admin/bugs');
  });

  it('selecting a row puts the report in the address', async () => {
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: /Cannot sign in/ }));
    expect(nav.goto.mock.calls.at(-1)![0]).toBe('?bug=B2');
  });

  it('shows no page to someone without either permission', async () => {
    perms.has = new Set();
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(calls.some((c) => c.op === 'BugReports')).toBe(false);
  });
});

describe('a bug report in the inspector', () => {
  it('shows what was said as typed, where it came from and who sent it', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    render(Page);
    const panel = await screen.findByRole('complementary', { name: 'Bug report' });
    const details = within(panel).getByText(/It jumps/);
    expect(details.textContent).toBe('It jumps\nwhen I scroll.');
    expect(details.closest('p')!.classList.contains('details')).toBe(true); // pre-wrap in the page's own styles
    const link = within(panel).getByRole('link', { name: '/emotes/1?tab=activity' });
    expect(link.getAttribute('href')).toBe('/emotes/1?tab=activity');
    expect(link.getAttribute('target')).toBe('_blank');
    expect(link.getAttribute('rel')).toContain('noopener');
    expect(within(panel).getByText('Chrome 131 · Windows · 1920×1080 · dark · mouse')).toBeTruthy();
    expect(within(panel).getByRole('link', { name: 'pixelmoth' }).getAttribute('href')).toBe('/admin/users/R1');
    expect(within(panel).getAllByText(/^2026\/12\/08 \d\d:\d\d$/)).toHaveLength(2); // sent and updated
  });

  it('opens a report that is not on this tab, from its own address', async () => {
    state.url = new URL('http://localhost/admin/bugs?status=done&bug=B9');
    BUGS = [bug({ id: 'B9', summary: 'Old one', status: 'DONE', doneAt: '2026-12-07T10:00:00Z' })];
    render(Page);
    expect(await screen.findByRole('heading', { name: 'Old one' })).toBeTruthy();
    expect(sent('BugReport')).toEqual({ id: 'B9' });
  });

  it('never makes a link out of a page that leaves the site', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    BUGS[0] = bug({ page: '//evil.example/x' });
    render(Page);
    const panel = await screen.findByRole('complementary', { name: 'Bug report' });
    await within(panel).findByText('//evil.example/x');
    expect(within(panel).queryByRole('link', { name: '//evil.example/x' })).toBeNull();
  });

  it('says when there are no details', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B3');
    render(Page);
    expect(await screen.findByText('Nothing more was said.')).toBeTruthy();
  });
});

describe('managing a bug report', () => {
  it('is left out without bugs.manage, and nothing asks for the assignees', async () => {
    perms.has = new Set(['bugs.view']);
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    render(Page);
    await screen.findByRole('heading', { name: 'Grid jumps' });
    expect(screen.queryByText('Manage')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Assign to me' })).toBeNull();
    expect(calls.some((c) => c.op === 'BugAssignees')).toBe(false);
    expect(screen.getAllByRole('combobox')).toHaveLength(2); // only the two filters
  });

  it('sets the status with one update and replaces the report with the answer', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    render(Page);
    await screen.findByRole('heading', { name: 'Grid jumps' });
    await fireEvent.change(select('Status'), { target: { value: 'DONE' } });
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B1', input: { status: 'DONE' } }));
    await waitFor(() => expect(select('Status').value).toBe('DONE'));
    // The list and the counts are asked again: the report may belong to another tab now.
    await waitFor(() => expect(calls.filter((c) => c.op === 'BugReports')).toHaveLength(2));
    expect(calls.filter((c) => c.op === 'BugReportCounts')).toHaveLength(2);
  });

  it('sets, clears and assigns with the fields the API takes', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B2');
    render(Page);
    await screen.findByRole('heading', { name: 'Cannot sign in with Kick' });
    await fireEvent.change(select('Priority'), { target: { value: 'HIGH' } });
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B2', input: { priority: 'HIGH' } }));
    await waitFor(() => expect(select('Priority').disabled).toBe(false));
    await fireEvent.change(select('Priority'), { target: { value: '' } });
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B2', input: { clearPriority: true } }));
    await waitFor(() => expect(select('Assignee').disabled).toBe(false));
    await fireEvent.change(select('Assignee'), { target: { value: 'S2' } });
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B2', input: { assigneeId: 'S2' } }));
    await waitFor(() => expect(select('Assignee').disabled).toBe(false));
    await fireEvent.change(select('Assignee'), { target: { value: '' } });
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B2', input: { unassign: true } }));
  });

  it('assigns to me in one click, and the button goes once it is so', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    render(Page);
    await screen.findByRole('heading', { name: 'Grid jumps' });
    await fireEvent.click(screen.getByRole('button', { name: 'Assign to me' }));
    await waitFor(() => expect(sent('UpdateBugReport')).toEqual({ id: 'B1', input: { assigneeId: 'ME' } }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Assign to me' })).toBeNull());
    expect(select('Assignee').value).toBe('ME');
  });

  it('waits while saving, then says why when it fails and lets another try go', async () => {
    state.url = new URL('http://localhost/admin/bugs?bug=B1');
    let fail = true;
    const ok = answer.update!;
    answer.update = (vars) => {
      if (fail) throw new Error('That account can’t be assigned bug reports.');
      return ok(vars);
    };
    render(Page);
    await screen.findByRole('heading', { name: 'Grid jumps' });
    await fireEvent.change(select('Priority'), { target: { value: 'LOW' } });
    expect((await screen.findByRole('alert')).textContent).toContain('can’t be assigned');
    await waitFor(() => expect(select('Priority').disabled).toBe(false));
    // The control is back on the value the server kept, not the one that was picked.
    expect(select('Priority').value).toBe('');
    fail = false;
    await fireEvent.change(select('Priority'), { target: { value: 'LOW' } });
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    await waitFor(() => expect(select('Priority').value).toBe('LOW'));
  });
});
