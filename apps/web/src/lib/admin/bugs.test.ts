import { describe, expect, it } from 'vitest';
import { bugFilterInput, bugFilters, bugsHref, priorityLabel, statusLabel, statusParam } from './bugs';

const sp = (q: string) => new URLSearchParams(q);
const url = (q = '') => new URL(`http://x/admin/bugs${q}`);

describe('the bug queue filters in the address', () => {
  it('defaults to the open tab, any priority and anyone', () => {
    expect(bugFilters(sp(''))).toEqual({ status: 'OPEN', priority: '', assignee: '', page: 1 });
  });
  it('reads the tab, the priority, the assignee and the page', () => {
    expect(bugFilters(sp('status=in_progress&priority=high&assignee=me&page=3'))).toEqual({ status: 'IN_PROGRESS', priority: 'HIGH', assignee: 'me', page: 3 });
  });
  it('drops what it does not know', () => {
    expect(bugFilters(sp('status=nope&priority=urgent&page=0'))).toEqual({ status: 'OPEN', priority: '', assignee: '', page: 1 });
    expect(bugFilters(sp('page=1.5')).page).toBe(1);
  });
  it('asks the API for exactly the tab, and null for the filters that are off', () => {
    expect(bugFilterInput(bugFilters(sp('status=done')))).toEqual({ statuses: ['DONE'], priority: null, assignee: null });
    expect(bugFilterInput(bugFilters(sp('priority=low&assignee=none')))).toEqual({ statuses: ['OPEN'], priority: 'LOW', assignee: 'none' });
  });
});

describe('bugsHref', () => {
  it('leaves the default tab out of the address', () => {
    expect(bugsHref(url('?status=done'), { status: 'open' })).toBe('/admin/bugs');
    expect(bugsHref(url(), { status: 'closed' })).toBe('?status=closed');
  });
  it('a filter change goes back to page 1 and closes the picked report', () => {
    expect(bugsHref(url('?status=done&page=4&bug=7'), { assignee: 'me' })).toBe('?status=done&assignee=me');
  });
  it('picking a report keeps the filters', () => {
    expect(bugsHref(url('?status=done&page=2'), { bug: '9' })).toBe('?status=done&page=2&bug=9');
    expect(bugsHref(url('?status=done&bug=9'), { bug: null })).toBe('?status=done');
  });
});

describe('words', () => {
  it('names statuses, priorities and the unset one', () => {
    expect(statusLabel('IN_PROGRESS')).toBe('In progress');
    expect(statusParam('IN_PROGRESS' as never)).toBe('in_progress');
    expect(priorityLabel('CRITICAL')).toBe('Critical');
    expect(priorityLabel(null)).toBe('Not set');
  });
});
