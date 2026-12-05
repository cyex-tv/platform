import { describe, expect, it } from 'vitest';
import { active, COLS_COOKIE, colsCookie, parseCols, readCols, shownPerPage, apiSort, apiVars, change, cleanTags, CLEARED, columnsFor, estimateColumns, MAX_COLUMNS, pageHolding, parse, perPageFor, ROWS, tileSpec, toSearch, UPLOAD_ROWS, without } from './params';

const u = (s: string) => parse(new URLSearchParams(s));

describe('browse params', () => {
  it('defaults', () => {
    const b = u('');
    expect(b).toMatchObject({ q: '', sort: 'top', window: 'week', kind: 'all', page: 1, tags: [] });
    expect(b).not.toHaveProperty('nsfw');
    expect(toSearch(b)).toBe('');
  });
  it('relevance needs a query', () => {
    expect(u('sort=relevance').sort).toBe('top');
    expect(u('q=pog').sort).toBe('relevance');
    expect(u('q=pog&sort=new').sort).toBe('new');
  });
  it('round trips', () => {
    const s = '?q=pog&sort=new&kind=animated&zw=1&wide=1&personal=1&tag=cat&tag=happy&page=3';
    expect(toSearch(u(s.slice(1)))).toBe(s);
  });
  it('filters on personal use: the PERSONAL_USE flag, a chip, and cleared with the rest', () => {
    const b = u('personal=1');
    expect(apiVars(b, 1, 150).flags).toEqual(['PERSONAL_USE']);
    expect(active(b).map((a) => a.label)).toEqual(['Personal use']);
    expect(without(b, 'personal')).toEqual({ personal: false });
    expect(toSearch(change(b, CLEARED))).toBe('');
  });
  it('has no NSFW filter: an old nsfw=1 link is ignored and dropped', () => {
    const b = u('nsfw=1&tag=cat');
    expect(toSearch(b)).toBe('?tag=cat');
    expect(active(b).map((a) => a.label)).toEqual(['#cat']);
    expect(apiVars(b, 1, 150).flags).toBeNull();
  });
  it('clamps pages and junk; an old n= is dropped', () => {
    expect(u('page=99999').page).toBe(1000);
    expect(u('page=-4').page).toBe(1);
    expect(u('page=x&kind=zzz').kind).toBe('all');
    expect(u('n=3').page).toBe(1);
    expect(toSearch(u('q=a&n=3'))).toBe('?q=a');
    expect(u('sort=zzz').sort).toBe('top');
  });
  it('a change resets the page count and follows the query', () => {
    const b = change(u('page=4'), { q: 'cat' });
    expect(b).toMatchObject({ q: 'cat', sort: 'relevance', page: 1 });
    expect(change(b, { q: '' }).sort).toBe('top');
  });
  it('lists active filters, one chip per tag', () => {
    expect(active(u('kind=still&wide=1')).map((a) => a.label)).toEqual(['Still', 'Wide']);
    expect(active(u('zw=1&tag=cat&tag=dog')).map((a) => a.label)).toEqual(['Zero-width', '#cat', '#dog']);
  });
  it('removes one filter at a time, a tag alone', () => {
    const b = u('zw=1&tag=cat&tag=dog&kind=animated');
    expect(change(b, without(b, 'tag:cat')).tags).toEqual(['dog']);
    expect(change(b, without(b, 'zeroWidth')).zeroWidth).toBe(false);
    expect(change(b, without(b, 'kind')).kind).toBe('all');
    expect(toSearch(change(b, CLEARED))).toBe('');
  });
});

describe('tags in the URL', () => {
  it('are cleaned, without repeats, ten at most', () => {
    expect(u('tag=%23CAT&tag=cat&tag=&tag=%20Dog%20').tags).toEqual(['cat', 'dog']);
    const many = Array.from({ length: 14 }, (_, i) => `tag=t${i}`).join('&');
    expect(u(many).tags).toHaveLength(10);
    expect(cleanTags(['a'.repeat(40)])[0]).toHaveLength(32);
  });
  it('change cleans tags too', () => {
    expect(change(u(''), { tags: ['#Pog', 'pog', 'Kek'] }).tags).toEqual(['pog', 'kek']);
  });
});

describe('trending', () => {
  it('is a sort with a window, the window only in the URL when it is not 7 days', () => {
    expect(u('sort=trending')).toMatchObject({ sort: 'trending', window: 'week' });
    expect(toSearch(u('sort=trending'))).toBe('?sort=trending');
    expect(toSearch(u('sort=trending&t=day'))).toBe('?sort=trending&t=day');
    expect(u('sort=trending&t=zzz').window).toBe('week');
    // A window without the Trending sort means nothing and is dropped.
    expect(toSearch(u('t=month'))).toBe('');
  });
  it('stays the sort when a query is typed', () => {
    expect(change(u('sort=trending&t=month'), { q: 'cat' })).toMatchObject({ sort: 'trending', window: 'month' });
  });
});

describe('apiSort and apiVars', () => {
  it('names the API order for each sort, relevance only with a query', () => {
    expect(apiSort(u('sort=new').sort)).toBe('NEW');
    expect(apiSort(u('').sort)).toBe('TOP');
    expect(apiSort(u('q=fern').sort)).toBe('RELEVANCE');
    expect(apiSort(u('sort=relevance').sort)).toBe('TOP');
    expect(apiSort(u('sort=trending').sort)).toBe('TRENDING');
  });
  it('sends every filter to the API', () => {
    expect(apiVars(u('q=pog&kind=still&zw=1&wide=1&tag=cat&exact=1&deleted=1&sort=trending&t=day'), 2, 120)).toEqual({
      query: 'pog',
      animated: false,
      sort: 'TRENDING',
      window: 'DAY',
      flags: ['ZERO_WIDTH', 'WIDE'],
      tags: ['cat'],
      exact: true,
      includeDeleted: true,
      page: 2,
      perPage: 120,
    });
  });
  it('leaves out what is off', () => {
    expect(apiVars(u(''), 1, 150)).toEqual({
      query: '',
      animated: null,
      sort: 'TOP',
      window: null,
      flags: null,
      tags: null,
      exact: null,
      includeDeleted: null,
      page: 1,
      perPage: 150,
    });
    expect(apiVars(u('kind=animated&sort=new&t=day'), 1, 150)).toMatchObject({ animated: true, window: null });
  });
});

describe('include deleted (staff)', () => {
  it('is off by default, round trips, shows a chip, and clears with the rest', () => {
    expect(u('').deleted).toBe(false);
    const b = u('q=pog&deleted=1');
    expect(b.deleted).toBe(true);
    expect(toSearch(b)).toBe('?q=pog&deleted=1');
    expect(active(b).map((a) => a.label)).toEqual(['Including deleted']);
    expect(without(b, 'deleted')).toEqual({ deleted: false });
    expect(toSearch(change(b, CLEARED))).toBe('?q=pog');
  });
});

describe('exact and select', () => {
  it('round-trip through the URL, leaving defaults out', () => {
    const b = u('q=cat&exact=1&select=1');
    expect(b).toMatchObject({ exact: true, select: true });
    expect(toSearch(b)).toBe('?q=cat&exact=1&select=1');
  });
  it('the old layout switch is gone from the URL', () => {
    expect(toSearch(u('q=cat&view=table'))).toBe('?q=cat');
  });
  it('exact needs a query', () => {
    expect(u('exact=1').exact).toBe(false);
    expect(change(u('q=cat&exact=1'), { q: '' }).exact).toBe(false);
    expect(active(u('q=KEKW&exact=1')).map((a) => a.key)).toEqual(['exact']);
  });
  it('a change keeps select mode but starts at page one', () => {
    const next = change(u('select=1&page=3'), { kind: 'animated' });
    expect(next).toMatchObject({ select: true, page: 1 });
  });
});

describe('browse params: emotes only (people are found from the header search)', () => {
  it('has no tab: an old ?tab=users address reads as the emote search', () => {
    expect('tab' in u('tab=users')).toBe(false);
    expect(toSearch(u('tab=users&q=fox&page=2'))).toBe('?q=fox&page=2');
    expect(toSearch(u('tab=users'))).toBe('');
  });
});

describe('full rows', () => {
  it('counts columns as auto-fill does: floor((width + gap) / (min + gap)), at least 1', () => {
    expect(columnsFor(1000, 150, 16)).toBe(6); // 1016 / 166
    expect(columnsFor(332, 150, 16)).toBe(2); // 348 / 166 = 2.09
    expect(columnsFor(315, 150, 16)).toBe(1); // 331 / 166 = 1.99
    expect(columnsFor(100, 150, 16)).toBe(1);
    expect(columnsFor(0, 150, 16)).toBe(1);
    expect(columnsFor(Number.NaN, 150, 16)).toBe(1);
    expect(columnsFor(335, 136, 8)).toBe(2); // a 375px phone: 343 / 144
    expect(columnsFor(280, 136, 8)).toBe(2); // a 320px phone: two tiles and the gap are 280
  });
  it('uses the phone grid under 640px', () => {
    expect(tileSpec(375)).toEqual({ min: 136, gap: 8 });
    expect(tileSpec(1280)).toEqual({ min: 150, gap: 16 });
    expect(tileSpec(1280, 160)).toEqual({ min: 160, gap: 16 });
  });
  it('a page is ROWS whole rows, up to the API page of 300', () => {
    expect(ROWS).toBe(15);
    expect(perPageFor(1)).toBe(15);
    expect(perPageFor(2)).toBe(30);
    expect(perPageFor(8)).toBe(120);
    expect(perPageFor(MAX_COLUMNS)).toBe(300);
    expect(perPageFor(MAX_COLUMNS + 6)).toBe(300);
    expect(perPageFor(0)).toBe(15);
    expect(perPageFor(Number.NaN)).toBe(15);
    for (let c = 1; c < 60; c++) expect(perPageFor(c) % ROWS).toBe(0);
  });
  it('an uploads page is UPLOAD_ROWS whole rows, up to the API page of 300', () => {
    expect(UPLOAD_ROWS).toBe(5);
    expect(perPageFor(1, UPLOAD_ROWS)).toBe(5);
    expect(perPageFor(8, UPLOAD_ROWS)).toBe(40);
    expect(perPageFor(MAX_COLUMNS, UPLOAD_ROWS)).toBe(100);
    expect(perPageFor(60, UPLOAD_ROWS)).toBe(300);
    expect(perPageFor(90, UPLOAD_ROWS)).toBe(300);
    expect(perPageFor(Number.NaN, UPLOAD_ROWS)).toBe(5);
    for (let c = 1; c < 90; c++) expect(perPageFor(c, UPLOAD_ROWS) % UPLOAD_ROWS).toBe(0);
  });
  it('guesses the columns from the window alone', () => {
    expect(estimateColumns()).toBe(8);
    expect(estimateColumns(375)).toBe(2);
    expect(estimateColumns(5000)).toBe(MAX_COLUMNS);
    expect(estimateColumns(1280)).toBeGreaterThan(1);
  });
  it('estimates what the layout makes: no rail or tray signed out, both signed in', () => {
    // 1280 wide, 1265 without the scrollbar: 1225 of room signed out; signed in 1265 - 40 - 272 - 324 = 629.
    expect(estimateColumns(1265)).toBe(7);
    expect(estimateColumns(1265, { signed: true })).toBe(3);
    expect(estimateColumns(1265, { signed: true, trayShut: true })).toBe(5);
    // The rail from 900px, the tray from 1100px; a phone has neither.
    expect(estimateColumns(1000, { signed: true })).toBe(4);
    expect(estimateColumns(1000)).toBe(5);
    expect(estimateColumns(375, { signed: true })).toBe(2);
    expect(estimateColumns(320)).toBe(2);
    expect(estimateColumns(1905)).toBe(11);
    expect(estimateColumns(1905, { signed: true })).toBe(7);
  });
  it('remembers the measured columns in a cookie the server can read', () => {
    expect(COLS_COOKIE).toBe('cyexCols');
    expect(colsCookie(7)).toBe('cyexCols=7; Path=/; Max-Age=31536000; SameSite=Lax');
    expect(colsCookie(99, true)).toBe(`cyexCols=${MAX_COLUMNS}; Path=/; Max-Age=31536000; SameSite=Lax; Secure`);
    expect(colsCookie(0)).toContain('cyexCols=1;');
    expect(parseCols('7')).toBe(7);
    for (const bad of ['0', '21', '-3', '7.5', 'x', '', '007x', null, undefined]) expect(parseCols(bad)).toBeNull();
    expect(readCols('a=1; cyexCols=11; b=2')).toBe(11);
    expect(readCols('a=1')).toBeNull();
    expect(readCols('xcyexCols=4')).toBeNull();
    expect(readCols('cyexCols=junk')).toBeNull();
    expect(readCols(undefined)).toBeNull();
  });
  it('cuts the first page to the rows the grid makes instead of asking again', () => {
    expect(shownPerPage(1, 120, 90)).toBe(90); // 8 columns loaded, 6 made
    expect(shownPerPage(1, 120, 120)).toBe(120);
    expect(shownPerPage(1, 120, 165)).toBe(120); // more needed: the load asks again
    expect(shownPerPage(2, 120, 90)).toBe(120); // later pages hold other emotes: asked again
  });
  it('keeps the first emote when the page size changes', () => {
    // Page 3 of 120 starts at emote 240: with 150 a page that is page 2 (emotes 150 to 299).
    expect(pageHolding((3 - 1) * 120, 150)).toBe(2);
    expect(pageHolding(0, 300)).toBe(1);
    expect(pageHolding(299, 300)).toBe(1);
    expect(pageHolding(300, 300)).toBe(2);
    expect(pageHolding(999_999_999, 15)).toBe(1000);
    expect(pageHolding(-5, 15)).toBe(1);
  });
});
