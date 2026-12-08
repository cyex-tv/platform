// The mock's bug reports (ADR 0062): the staff queue and its filters, filing with the one-per-ten-minutes
// limit, the account hold (MOCK_BUGS_BLOCKED=1), and a change replacing the report.
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

/** A port nothing listens on: the system picks it. A random pick from a small range could land on
    a mock this file already started, and the new one then failed to listen while the test talked to
    the old one (a held account answering where a fresh one was meant). */
const freePort = () =>
  new Promise((resolve, reject) => {
    const srv = createServer();
    srv.once('error', reject);
    srv.listen(0, () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
  });

const children = [];
async function start(env = {}) {
  const port = await freePort();
  const base = `http://localhost:${port}`;
  children.push(spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(port), ...env }, stdio: 'ignore' }));
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`${base}/mock/nothing`);
      return base;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  throw new Error('mock did not start');
}
let BASE;
let HELD;
beforeAll(async () => {
  BASE = await start();
  HELD = await start({ MOCK_BUGS_BLOCKED: '1' });
}, 20000);
afterAll(() => children.forEach((c) => c.kill()));

const SIGNED = 'mock_session=1';
const STAFF = 'mock_session=1; mock_admin=1';
const gql = async (base, query, variables = {}, cookie = STAFF) =>
  (await fetch(`${base}/v1/gql`, { method: 'POST', headers: { 'content-type': 'application/json', cookie }, body: JSON.stringify({ query, variables }) })).json();
const code = (r) => r.errors?.[0]?.extensions?.code;

const REPORT = `mutation ReportBug($input: BugReportInput!) { reportBug(input: $input) { id } }`;
const LIST = `query BugReports($page: Int!, $perPage: Int!, $filter: BugReportFilter) { bugReports(page: $page, perPage: $perPage, filter: $filter) { total page perPage items { id summary status priority assignee { id } createdAt doneAt } } }`;
const COUNTS = `query BugReportCounts { bugReportCounts { open inProgress done closed mine } }`;
const UPDATE = `mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) { updateBugReport(id: $id, input: $input) { id status priority assignee { id } doneAt } }`;
const ME = `query Me { me { id bugReportsBlocked } }`;
// Account IDs leave the mock as Snowflakes (ADR 0027), so they are read from its answers.
const myId = async () => (await gql(BASE, ME, {}, SIGNED)).data.me.id;
const input = (over = {}) => ({ summary: 'The grid jumps', details: 'When I scroll.', page: '/emotes?code=x', client: 'Chrome 131 · Windows', ...over });

describe('the staff queue', () => {
  it('lists open and in progress reports by default, newest first, and counts every status', async () => {
    const r = (await gql(BASE, LIST, { page: 1, perPage: 30 })).data.bugReports;
    expect(r.items.length).toBe(r.total);
    expect(r.items.every((b) => b.status === 'OPEN' || b.status === 'IN_PROGRESS')).toBe(true);
    const times = r.items.map((b) => Date.parse(b.createdAt));
    expect(times).toEqual([...times].sort((a, b) => b - a));
    const c = (await gql(BASE, COUNTS)).data.bugReportCounts;
    expect(c.open + c.inProgress).toBe(r.total);
    expect(c.done).toBeGreaterThan(0);
    expect(c.closed).toBeGreaterThan(0);
  });

  it('filters by status, priority and assignee', async () => {
    const ME_ID = await myId();
    const one = async (filter) => (await gql(BASE, LIST, { page: 1, perPage: 50, filter })).data.bugReports.items;
    expect((await one({ statuses: ['DONE'] })).every((b) => b.status === 'DONE')).toBe(true);
    expect((await one({ statuses: ['OPEN', 'IN_PROGRESS'], priority: 'CRITICAL' })).every((b) => b.priority === 'CRITICAL')).toBe(true);
    expect((await one({ assignee: 'none' })).every((b) => b.assignee === null)).toBe(true);
    const mine = await one({ statuses: ['OPEN', 'IN_PROGRESS', 'DONE', 'CLOSED'], assignee: 'me' });
    expect(mine.length).toBeGreaterThan(0);
    expect(mine.every((b) => b.assignee?.id === ME_ID)).toBe(true);
  });

  it('pages', async () => {
    const r = (await gql(BASE, LIST, { page: 2, perPage: 2, filter: { statuses: ['OPEN', 'IN_PROGRESS', 'DONE', 'CLOSED'] } })).data.bugReports;
    expect(r).toMatchObject({ page: 2, perPage: 2 });
    expect(r.items).toHaveLength(2);
  });

  it('is for staff only', async () => {
    expect(code(await gql(BASE, LIST, { page: 1, perPage: 5 }, SIGNED))).toBe('forbidden');
    expect(code(await gql(BASE, COUNTS, {}, SIGNED))).toBe('forbidden');
  });
});

describe('changing a report', () => {
  const id = async () => (await gql(BASE, LIST, { page: 1, perPage: 50, filter: { statuses: ['OPEN'] } })).data.bugReports.items[0].id;

  it('sets the status, stamping and clearing the done time', async () => {
    const b = await id();
    const done = (await gql(BASE, UPDATE, { id: b, input: { status: 'DONE' } })).data.updateBugReport;
    expect(done.status).toBe('DONE');
    expect(Date.parse(done.doneAt)).toBeGreaterThan(0);
    const back = (await gql(BASE, UPDATE, { id: b, input: { status: 'OPEN' } })).data.updateBugReport;
    expect(back).toMatchObject({ status: 'OPEN', doneAt: null });
  });

  it('sets, clears and assigns a priority and an assignee', async () => {
    const b = await id();
    const other = (await gql(BASE, `query BugAssignees { bugAssignees { id displayName } }`)).data.bugAssignees.find((a) => a.displayName === 'quietoak').id;
    expect((await gql(BASE, UPDATE, { id: b, input: { priority: 'HIGH', assigneeId: other } })).data.updateBugReport).toMatchObject({ priority: 'HIGH', assignee: { id: other } });
    expect((await gql(BASE, UPDATE, { id: b, input: { clearPriority: true, unassign: true } })).data.updateBugReport).toMatchObject({ priority: null, assignee: null });
    expect(code(await gql(BASE, UPDATE, { id: b, input: { assigneeId: '01JD8X0000000000000000NOBD' } }))).toBe('invalid_input');
  });

  it('needs staff', async () => {
    expect(code(await gql(BASE, UPDATE, { id: await id(), input: { status: 'CLOSED' } }, SIGNED))).toBe('forbidden');
  });
});

describe('filing a report', () => {
  it('lands open with no priority, from the signed-in account, and a second one waits ten minutes', async () => {
    const before = (await gql(BASE, COUNTS)).data.bugReportCounts.open;
    const sent = await gql(BASE, REPORT, { input: input() }, SIGNED);
    expect(sent.data.reportBug.id).toBeTruthy();
    expect((await gql(BASE, COUNTS)).data.bugReportCounts.open).toBe(before + 1);
    const again = await gql(BASE, REPORT, { input: input() }, SIGNED);
    expect(code(again)).toBe('bug_report_too_soon');
    expect(again.errors[0].message).toMatch(/^You can send another bug report in (9|10) minutes\.$/);
  });

  it('checks the words', async () => {
    expect(code(await gql(HELD, REPORT, { input: input({ summary: 'ab' }) }, SIGNED))).toBe('bug_reports_blocked'); // the hold comes first
    const fresh = await start();
    expect(code(await gql(fresh, REPORT, { input: input({ summary: ' ab ' }) }, SIGNED))).toBe('invalid_input');
    expect(code(await gql(fresh, REPORT, { input: input({ summary: 'x'.repeat(121) }) }, SIGNED))).toBe('invalid_input');
    expect(code(await gql(fresh, REPORT, { input: input({ details: 'x'.repeat(4001) }) }, SIGNED))).toBe('invalid_input');
  }, 20000);

  it('needs a signed-in account', async () => {
    expect(code(await gql(BASE, REPORT, { input: input() }, ''))).toBe('signed_out');
  });
});

describe('a held account', () => {
  it('sees it in Me and is refused with the API’s code', async () => {
    expect((await gql(HELD, ME, {}, SIGNED)).data.me.bugReportsBlocked).toBe(true);
    expect((await gql(BASE, ME, {}, SIGNED)).data.me.bugReportsBlocked).toBe(false);
    expect(code(await gql(HELD, REPORT, { input: input() }, SIGNED))).toBe('bug_reports_blocked');
  });
});
