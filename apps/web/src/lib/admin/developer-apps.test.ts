import { describe, expect, it } from 'vitest';
import { appFilters, appQuery, appsHref, safeHomepage, sameScopes, scopeShort } from './developer-apps';

const at = (s = '') => new URL(`http://x/admin/apps${s}`);
const read = (s: string) => appFilters(at(s).searchParams);

describe('the developer apps filters', () => {
  it('reads the address and ignores what it doesn’t know', () => {
    expect(read('')).toEqual({ q: '', state: '', scope: '', sort: '', page: 1 });
    expect(read('?q=deck&status=revoked&scope=sets.emotes&sort=used&page=3')).toEqual({ q: 'deck', state: 'revoked', scope: 'sets.emotes', sort: 'used', page: 3 });
    expect(read('?status=mystery&scope=made.up&sort=x&page=-1')).toEqual({ q: '', state: '', scope: '', sort: '', page: 1 });
  });
  it('asks the API for a state, or for the apps with removed scopes', () => {
    expect(appQuery(read(''))).toEqual({ filter: { search: null, status: null, scope: null, limited: null }, sort: 'NEWEST' });
    expect(appQuery(read('?q=%20a%20&status=paused&sort=users'))).toEqual({ filter: { search: 'a', status: 'PAUSED', scope: null, limited: null }, sort: 'USERS' });
    expect(appQuery(read('?status=limited')).filter).toMatchObject({ status: null, limited: true });
  });
  it('goes back to page 1 when the list changes, not when an app is picked', () => {
    expect(appsHref(at('?page=2&app=1'), { status: 'active' })).toBe('?app=1&status=active');
    expect(appsHref(at('?page=2'), { app: '7' })).toBe('?page=2&app=7');
    expect(appsHref(at('?page=2'), { page: 1 })).toBe('/admin/apps');
  });
});

describe('an app in words', () => {
  it('compares scopes in any order and names an unknown one by its ID', () => {
    expect(sameScopes(['a', 'b'], ['b', 'a'])).toBe(true);
    expect(sameScopes(['a'], ['a', 'b'])).toBe(false);
    expect(scopeShort('new.scope')).toBe('new.scope');
  });
  it('links a homepage only when it is https', () => {
    expect(safeHomepage('https://example.com')).toBe('https://example.com/');
    for (const bad of ['http://example.com', 'javascript:alert(1)', 'nope', null]) expect(safeHomepage(bad)).toBeNull();
  });
});
