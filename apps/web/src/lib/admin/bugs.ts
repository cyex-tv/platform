// The bug report queue (ADR 0062): the status tab, the filters, the page and the picked report live in
// the address (?status=&priority=&assignee=&page=&bug=), so a reload, Back and a shared link show the
// same list. Pure, so it is tested.
import type { BugReportPriority, BugReportStatus } from '$lib/gql/graphql';

export const STATUSES: { value: BugReportStatus; param: string; label: string }[] = [
  { value: 'OPEN' as BugReportStatus, param: 'open', label: 'Open' },
  { value: 'IN_PROGRESS' as BugReportStatus, param: 'in_progress', label: 'In progress' },
  { value: 'DONE' as BugReportStatus, param: 'done', label: 'Done' },
  { value: 'CLOSED' as BugReportStatus, param: 'closed', label: 'Closed' },
];

export const PRIORITIES: { value: BugReportPriority; label: string }[] = [
  { value: 'LOW' as BugReportPriority, label: 'Low' },
  { value: 'MEDIUM' as BugReportPriority, label: 'Medium' },
  { value: 'HIGH' as BugReportPriority, label: 'High' },
  { value: 'CRITICAL' as BugReportPriority, label: 'Critical' },
];

export const statusLabel = (s: string) => STATUSES.find((x) => x.value === s)?.label ?? s;
export const priorityLabel = (p: string | null | undefined) => PRIORITIES.find((x) => x.value === p)?.label ?? 'Not set';

/** What `assignee` can be besides an account's ID. */
export type AssigneeFilter = '' | 'me' | 'none' | (string & {});

export type BugFilters = { status: BugReportStatus; priority: BugReportPriority | ''; assignee: AssigneeFilter; page: number };

/** The filters an address holds; an unknown status or priority falls back, a page that is not a whole number from 1 is dropped. */
export function bugFilters(sp: URLSearchParams): BugFilters {
  const s = (sp.get('status') ?? '').toLowerCase();
  const pr = (sp.get('priority') ?? '').toUpperCase();
  const p = Number(sp.get('page'));
  return {
    status: STATUSES.find((x) => x.param === s)?.value ?? STATUSES[0].value,
    priority: PRIORITIES.find((x) => x.value === pr)?.value ?? '',
    assignee: sp.get('assignee') ?? '',
    page: Number.isInteger(p) && p >= 1 && p <= 100000 ? p : 1,
  };
}

/** The `filter` argument of `bugReports` for these filters. */
export function bugFilterInput(f: BugFilters) {
  return { statuses: [f.status], priority: f.priority || null, assignee: f.assignee || null };
}

/** The address with `patch` applied (null or '' removes a key; the default tab is left out). A change to a filter goes back to page 1 and closes the picked report. */
export function bugsHref(url: URL, patch: Partial<Record<'status' | 'priority' | 'assignee' | 'page' | 'bug', string | number | null>>): string {
  const q = new URLSearchParams(url.searchParams);
  const filterChanged = 'status' in patch || 'priority' in patch || 'assignee' in patch;
  for (const [k, v] of Object.entries(patch)) {
    if (v === null || v === '' || v === undefined || (k === 'page' && Number(v) === 1) || (k === 'status' && v === STATUSES[0].param)) q.delete(k);
    else q.set(k, String(v));
  }
  if (filterChanged && !('page' in patch)) q.delete('page');
  if (filterChanged && !('bug' in patch)) q.delete('bug');
  const s = q.toString();
  return s ? `?${s}` : url.pathname;
}

/** The URL parameter of a status. */
export const statusParam = (s: BugReportStatus) => STATUSES.find((x) => x.value === s)?.param ?? 'open';
