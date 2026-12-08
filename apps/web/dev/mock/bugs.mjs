// Mock API: bug reports (ADR 0062). See ../mock-api.mjs. Eleven reports to look at (every status and
// priority, assigned and not, one with the longest text the API takes, unbroken), the one-per-ten-minutes
// limit, and the account hold (MOCK_BUGS_BLOCKED=1). Staff reads and changes are the mock's admin mode (MOCK_ADMIN=1).
import { ME_ID, ME_SUMMARY, OWNERS } from './config.mjs';
import { err } from './sets.mjs';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const ago = (ms) => new Date(Date.now() - ms).toISOString();
const ID = (n) => `9100000000${String(n).padStart(9, '0')}`;
const who = (a) => ({ id: a.id, displayName: a.displayName, avatar: a.avatar });

/** Who can be assigned: the accounts holding bugs.view or bugs.manage. */
export const ASSIGNEES = [ME_SUMMARY, OWNERS[1], OWNERS[2]].map(who);

const WIDE = 'W'.repeat(120);
const LONG_DETAILS = 'Unbroken'.repeat(500);
const LONG_PAGE = `/emotes/${'a'.repeat(480)}`;
const LONG_CLIENT = `Chrome 131 · Windows · 1920×1080 · dark · mouse · ${'x'.repeat(240)}`.slice(0, 300);

// status, priority, summary, details, page, client, reporter, assignee, age
const SEED = [
  ['OPEN', null, 'The emote grid jumps when I scroll back up', 'Scroll down the front page for a while and back up: the grid shifts about 40px and I lose my place.\nHappens in Firefox too.', '/', 'Chrome 131 · Windows · 1920×1080 · dark · mouse', 3, null, 12 * MINUTE],
  ['OPEN', 'HIGH', 'Upload says done but the emote never shows in my set', 'I uploaded Pog2, it said it was sent, and after an hour it still isn’t in Your emotes.', '/me/emotes', 'Firefox 133 · Linux · 1440×900 · dark · mouse', 4, 1, 2 * HOUR],
  ['OPEN', 'CRITICAL', 'Cannot sign in with Kick', 'The Kick button goes back to the sign-in page with no error. Tried three times.', '/signin?back=%2Fshop', 'Safari 18 · macOS · 1512×860 · light · mouse', 5, 0, 5 * HOUR],
  ['IN_PROGRESS', 'MEDIUM', 'Search ignores the animated filter on phones', 'On my phone the Animated filter chip is on but static emotes still show.', '/search?q=cat&animated=1', 'Chrome 131 · Android · 390×844 · dark · touch', 6, 0, DAY + 3 * HOUR],
  ['IN_PROGRESS', 'LOW', 'Typo on the subscription page', 'It says "recieve" under the gift options.', '/subscription', 'Edge 131 · Windows · 1366×768 · light · mouse', 7, 2, 2 * DAY],
  ['OPEN', 'LOW', 'The <b>emote</b> page & its “Copy link” button', 'The button label shows as "Copy lnik" when the page is in light theme & zoomed to 200%. <script>alert(1)</script>', '/emotes/1', 'Firefox 133 · Windows · 1280×720 · light · mouse', 8, null, 3 * DAY],
  ['DONE', 'HIGH', 'Notifications bell never clears', 'I mark everything read and the number comes back after a refresh.', '/me/notifications', 'Chrome 131 · Windows · 1920×1080 · dark · mouse', 9, 0, 6 * DAY, 4 * DAY],
  ['DONE', 'MEDIUM', 'Avatar looks blurry in the header', '', '/', 'Safari 17 · iOS · 390×844 · dark · touch', 10, 1, 9 * DAY, 8 * DAY],
  ['CLOSED', null, 'Can you add a dark mode', 'There already is one, in the header.', '/emotes', 'Chrome 131 · Windows · 1920×1080 · light · mouse', 11, 2, 12 * DAY, 11 * DAY],
  ['CLOSED', 'LOW', 'Same as the grid bug', 'Duplicate of the scrolling report.', '/', 'Chrome 130 · Windows · 1920×1080 · dark · mouse', 3, 0, 14 * DAY, 13 * DAY],
  // The longest text the API takes, with nothing to break on.
  ['OPEN', 'MEDIUM', WIDE, LONG_DETAILS, LONG_PAGE, LONG_CLIENT, 2, 1, 40 * DAY],
];

export const BUGS = SEED.map(([status, priority, summary, details, page, client, reporter, assignee, age, doneAfter], n) => ({
  id: ID(n + 1),
  summary,
  details,
  page,
  client,
  status,
  priority,
  reporter: who(OWNERS[reporter]),
  assignee: assignee === null ? null : ASSIGNEES[assignee],
  createdAt: ago(age),
  updatedAt: ago(doneAfter ? age - doneAfter : age),
  doneAt: doneAfter ? ago(age - doneAfter) : null,
}));
let next = BUGS.length + 1;

// One report per account every 10 minutes (the API checks the newest `created_at`).
const LIMIT_MS = 10 * MINUTE;
const lastAt = new Map();

/** The account hold, as `Me.bugReportsBlocked` says it. */
export const bugsBlocked = () => process.env.MOCK_BUGS_BLOCKED === '1';

const counts = () => {
  const n = (s) => BUGS.filter((b) => b.status === s).length;
  return { open: n('OPEN'), inProgress: n('IN_PROGRESS'), done: n('DONE'), closed: n('CLOSED'), mine: BUGS.filter((b) => b.assignee?.id === ME_ID && (b.status === 'OPEN' || b.status === 'IN_PROGRESS')).length };
};
/** Open and in progress, for the admin rail (AdminCounts). */
export const bugsWaiting = () => ({ open: counts().open, inProgress: counts().inProgress });

const out = (b) => ({ ...b, reporter: b.reporter ? { ...b.reporter } : null, assignee: b.assignee ? { ...b.assignee } : null });

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInBugs(op, body, v, ADMIN) {
  const staff = () => (ADMIN ? null : err('Requires bugs.view or bugs.manage.', 'forbidden'));
  switch (op) {
    case 'ReportBug': {
      if (bugsBlocked()) return err('Your account can’t send bug reports.', 'bug_reports_blocked');
      const summary = String(v.input?.summary ?? '').trim();
      const details = String(v.input?.details ?? '').trim();
      if (summary.length < 3 || summary.length > 120) return err('A summary is 3 to 120 characters.', 'invalid_input');
      if (details.length > 4000) return err('Details can be up to 4.000 characters.', 'invalid_input');
      const last = lastAt.get(ME_ID);
      if (last && Date.now() - last < LIMIT_MS) {
        const left = Math.ceil((LIMIT_MS - (Date.now() - last)) / MINUTE);
        return err(`You can send another bug report in ${left} ${left === 1 ? 'minute' : 'minutes'}.`, 'bug_report_too_soon');
      }
      const page = String(v.input?.page ?? '');
      const now = new Date().toISOString();
      const b = { id: ID(next++), summary, details, page: page.startsWith('/') ? page.slice(0, 500) : '/', client: String(v.input?.client ?? '').slice(0, 300),
        status: 'OPEN', priority: null, reporter: who(ME_SUMMARY), assignee: null, createdAt: now, updatedAt: now, doneAt: null };
      BUGS.unshift(b);
      lastAt.set(ME_ID, Date.now());
      return { data: { reportBug: { id: b.id } } };
    }
    case 'BugReports': {
      const no = staff();
      if (no) return no;
      const f = v.filter ?? {};
      const statuses = f.statuses?.length ? f.statuses : ['OPEN', 'IN_PROGRESS'];
      const rows = BUGS.filter((b) => statuses.includes(b.status)
        && (!f.priority || b.priority === f.priority)
        && (!f.assignee || (f.assignee === 'none' ? !b.assignee : b.assignee?.id === (f.assignee === 'me' ? ME_ID : f.assignee))))
        .sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt));
      const perPage = Math.min(100, Math.max(1, v.perPage ?? 30));
      const page = Math.max(1, v.page ?? 1);
      return { data: { bugReports: { items: rows.slice((page - 1) * perPage, page * perPage).map(out), total: rows.length, page, perPage } } };
    }
    case 'BugReport': {
      const no = staff();
      if (no) return no;
      const b = BUGS.find((x) => x.id === v.id);
      return { data: { bugReport: b ? out(b) : null } };
    }
    case 'BugReportCounts': {
      const no = staff();
      if (no) return no;
      return { data: { bugReportCounts: counts() } };
    }
    case 'BugAssignees': {
      if (!ADMIN) return err('Requires bugs.manage.', 'forbidden');
      return { data: { bugAssignees: ASSIGNEES.map((a) => ({ ...a })) } };
    }
    case 'UpdateBugReport': {
      if (!ADMIN) return err('Requires bugs.manage.', 'forbidden');
      const b = BUGS.find((x) => x.id === v.id);
      if (!b) return err('Not found.', 'not_found');
      const i = v.input ?? {};
      if (i.priority && i.clearPriority) return err('Set a priority or clear it, not both.', 'invalid_input');
      if (i.assigneeId && i.unassign) return err('Assign someone or unassign, not both.', 'invalid_input');
      let assignee = b.assignee;
      if (i.assigneeId) {
        assignee = ASSIGNEES.find((a) => a.id === i.assigneeId);
        if (!assignee) return err('That account can’t be assigned bug reports.', 'invalid_input');
      }
      if (i.unassign) assignee = null;
      const now = new Date().toISOString();
      if (i.status && i.status !== b.status) {
        const finished = i.status === 'DONE' || i.status === 'CLOSED';
        b.doneAt = finished ? now : null;
        b.status = i.status;
      }
      if (i.priority) b.priority = i.priority;
      if (i.clearPriority) b.priority = null;
      b.assignee = assignee;
      b.updatedAt = now;
      return { data: { updateBugReport: out(b) } };
    }
    default:
      return null;
  }
}
