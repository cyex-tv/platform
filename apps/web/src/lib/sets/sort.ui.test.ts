import { afterEach, describe, expect, it } from 'vitest';
import { loadSort, saveSort, sortMembers, sortWhenLoaded, SORT_KEY } from './sort';

const m = (name: string, addedAt: string | null) => ({ name, addedAt });
const items = [m('beta', '2026-11-02T00:00:00Z'), m('Alpha', '2026-11-03T00:00:00Z'), m('gamma', '2026-11-01T00:00:00Z'), m('delta', null)];

afterEach(() => localStorage.clear());

describe('set sort', () => {
  it('keeps the loaded order by default and never changes the input', () => {
    const copy = [...items];
    expect(sortMembers(items, 'default').map((x) => x.name)).toEqual(['beta', 'Alpha', 'gamma', 'delta']);
    expect(items).toEqual(copy);
  });
  it('sorts by name ignoring case', () => {
    expect(sortMembers(items, 'name').map((x) => x.name)).toEqual(['Alpha', 'beta', 'delta', 'gamma']);
  });
  it('sorts newest and oldest added; a missing date counts as oldest', () => {
    expect(sortMembers(items, 'newest').map((x) => x.name)).toEqual(['Alpha', 'beta', 'gamma', 'delta']);
    expect(sortMembers(items, 'oldest').map((x) => x.name)).toEqual(['delta', 'gamma', 'beta', 'Alpha']);
  });
  it('remembers the choice per device and ignores junk', () => {
    expect(loadSort()).toBe('default');
    saveSort('newest');
    expect(loadSort()).toBe('newest');
    localStorage.setItem(SORT_KEY, 'sideways');
    expect(loadSort()).toBe('default');
    saveSort('default');
    expect(localStorage.getItem(SORT_KEY)).toBeNull();
  });
  it('a list loaded in pages keeps its loaded order until every member is there', () => {
    expect(sortWhenLoaded('newest', 120, 300)).toBe('default');
    expect(sortWhenLoaded('newest', 300, 300)).toBe('newest');
    expect(sortWhenLoaded('name', 0, 0)).toBe('name');
  });
});
