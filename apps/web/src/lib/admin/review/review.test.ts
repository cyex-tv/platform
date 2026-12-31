import { describe, expect, it } from 'vitest';
import { actionOfKey, allOf, asksReason, bothNote, keyOf, PERSONAL_DENIED_WIDE, reasonArg, reasonOrNone, verdictLabel, verdictsFor } from './actions';
import { hasExplicitFilters, keptFilters, loadFilters, loadView, restoredFilters, saveFilters, saveView } from './view';
import { canRequeue, decisionOf, lastVerdict } from './resolved';

const both = { listing: true, personal: true };
const listingOnly = { listing: true, personal: false };
const personalOnly = { listing: false, personal: true };
const remover = { ...both, remove: true };
const sized = (w: number, h: number) => ({ files: [{ name: '1x.webp', width: w, height: h }] });

describe('verdicts', () => {
  it('makes Approve (the listing alone) the primary of the main queue, Approve both quieter', () => {
    const v = verdictsFor('main', both);
    expect(v.primary).toBe('listing');
    expect(verdictLabel(v.primary!)).toBe('Approve');
    expect(v.negative).toBe('deny-listing');
    expect(verdictLabel(v.negative!)).toBe('Deny listing');
    expect(v.quiet).toBe('both');
    expect(v.more).toEqual(['personal', 'deny-personal']);
    expect(v.remove).toBeNull();
  });

  it('gives a listing-only reviewer Approve and Deny listing', () => {
    const v = verdictsFor('main', listingOnly);
    expect(allOf(v)).toEqual(['listing', 'deny-listing']);
  });

  it('gives Delete to who may delete, in both queues, by its own key', () => {
    for (const mode of ['main', 'personal'] as const) {
      expect(verdictsFor(mode, remover).remove).toBe('delete');
      expect(actionOfKey('Delete', mode, remover)).toBe('delete');
      expect(actionOfKey('Delete', mode, both)).toBeNull();
      expect(actionOfKey('Delete', mode, remover, true)).toBeNull();
      expect(keyOf('delete', mode)).toBe('Del');
    }
  });

  it('gives the personal queue Approve and Deny personal use only', () => {
    const v = verdictsFor('personal', both);
    expect(allOf(v)).toEqual(['personal', 'deny-personal']);
    expect(verdictLabel('personal', 'personal')).toBe('Approve personal use');
    expect(allOf(verdictsFor('personal', listingOnly))).toEqual([]);
    expect(allOf(verdictsFor('main', personalOnly))).toEqual([]);
  });

  it('maps keys to what the reviewer is offered', () => {
    expect(actionOfKey('a', 'main', both)).toBe('listing');
    expect(actionOfKey('B', 'main', both)).toBe('both');
    expect(actionOfKey('r', 'main', both)).toBe('deny-listing');
    expect(actionOfKey('b', 'main', listingOnly)).toBeNull();
    expect(actionOfKey('a', 'personal', both)).toBe('personal');
    expect(actionOfKey('r', 'personal', both)).toBe('deny-personal');
    expect(actionOfKey('z', 'main', both)).toBeNull();
    // N moves on (review-keys.ts): it is not a verdict. Denying personal use is Shift+P.
    expect(actionOfKey('n', 'main', both)).toBeNull();
    expect(actionOfKey('P', 'main', both, true)).toBe('deny-personal');
    expect(actionOfKey('p', 'main', both)).toBe('personal');
    expect(actionOfKey('a', 'main', both, true)).toBeNull();
    expect(actionOfKey('r', 'personal', both, true)).toBeNull();
    expect(keyOf('both')).toBe('B');
    expect(keyOf('deny-personal', 'personal')).toBe('D');
  });

  it('says personal use will be denied for an emote wider than 3:1', () => {
    expect(bothNote(sized(128, 32))).toBe(PERSONAL_DENIED_WIDE);
    expect(bothNote(sized(96, 32))).toBeNull();
  });

  it('asks for a reason on deletions and denials, and sends none when it is empty', () => {
    expect(asksReason('delete')).toBe(true);
    expect(asksReason('deny-listing')).toBe(true);
    expect(asksReason('listing')).toBe(false);
    expect(reasonOrNone('  ')).toBeUndefined();
    expect(reasonOrNone(null)).toBeUndefined();
    expect(reasonOrNone(' Blurry ')).toBe('Blurry');
    // What a deletion sends: null for none, never an empty string.
    expect(reasonArg(undefined)).toBeNull();
    expect(reasonArg('  ')).toBeNull();
    expect(reasonArg(' Blurry ')).toBe('Blurry');
  });
});

describe('the remembered view', () => {
  const memory = () => {
    const m = new Map<string, string>();
    return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  };

  it('is remembered per staff member, grid by default', () => {
    const s = memory();
    expect(loadView('A', s)).toBe('grid');
    saveView('A', 'focus', s);
    saveView('B', 'list', s);
    expect(loadView('A', s)).toBe('focus');
    expect(loadView('B', s)).toBe('list');
  });

  it('falls back to the default when storage throws or holds junk', () => {
    const broken = { getItem: () => { throw new Error('denied'); }, setItem: () => { throw new Error('full'); } };
    expect(loadView('A', broken)).toBe('grid');
    expect(() => saveView('A', 'list', broken)).not.toThrow();
    const s = memory();
    s.setItem('cyex.review.view.A', 'carousel');
    expect(loadView('A', s)).toBe('grid');
  });
});

describe('a resolved decision', () => {
  const row = (action: string, at: string, after: object = {}, actorId: string | null = 'STAFF') => ({ id: at, action, actorId, before: null, after: JSON.stringify(after), createdAt: at });

  it('reads both approvals, who decided, when and why', () => {
    const e = { state: 'APPROVED', createdAt: '2026-11-01T00:00:00Z', approvals: { publicListing: 'APPROVED' as const, personalUse: 'DENIED' as const } };
    const d = decisionOf(e, [row('emote.note_added', '2026-11-03T00:00:00Z'), row('emote.approvals_changed', '2026-11-02T00:00:00Z', { reason: 'Too busy at 1x' }), row('emote.approved', '2026-11-01T10:00:00Z')]);
    expect(d.refused).toBeNull();
    expect(d.parts).toEqual([
      { label: 'Listing', value: 'Approved', tone: 'ok' },
      { label: 'Personal', value: 'Denied', tone: 'bad' },
    ]);
    expect(d.by).toBe('STAFF');
    expect(d.at).toBe('2026-11-02T00:00:00Z');
    expect(d.reason).toBe('Too busy at 1x');
  });

  it('says rejected, with no reason when none was given', () => {
    const d = decisionOf({ state: 'REJECTED', createdAt: 'x' }, [row('emote.rejected', '2026-11-02T00:00:00Z', { reason: null })]);
    expect(d.refused).toBe('Rejected');
    expect(d.parts).toEqual([]);
    expect(d.reason).toBeNull();
  });

  it('knows nothing of who or when before the history loads', () => {
    const d = decisionOf({ state: 'APPROVED', createdAt: 'x', approvals: { publicListing: 'APPROVED', personalUse: 'PENDING' } });
    expect(d.by).toBeNull();
    expect(d.at).toBeNull();
    expect(lastVerdict([])).toBeNull();
  });

  it('can go back to the queue only while pending', () => {
    expect(canRequeue({ state: 'PENDING' })).toBe(true);
    expect(canRequeue({ state: 'APPROVED' })).toBe(false);
  });
});

describe('kept sort and filters', () => {
  const store = () => {
    const m = new Map<string, string>();
    return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
  };
  const params = (q: string) => new URLSearchParams(q);

  it('keeps the sort and origin filters per account and drops what is odd', () => {
    const s = store();
    saveFilters('A', { sort: 'name', order: 'asc', region: 'EUROPE', script: 'CYRILLIC' }, s);
    expect(loadFilters('A', s)).toEqual({ sort: 'name', order: 'asc', region: 'EUROPE', script: 'CYRILLIC' });
    expect(loadFilters('B', s)).toEqual({});
    expect(keptFilters((k) => ({ sort: 'bogus', order: 'sideways', region: '<x>', country: 'DE' })[k])).toEqual({ country: 'DE' });
  });
  it('forgets them when nothing is set any more', () => {
    const s = store();
    saveFilters('A', { sort: 'name' }, s);
    saveFilters('A', {}, s);
    expect(loadFilters('A', s)).toEqual({});
  });
  it('survives broken storage', () => {
    expect(loadFilters('A', { getItem: () => '{not json' })).toEqual({});
    expect(loadFilters('A', null)).toEqual({});
  });
  it('comes back only when the address names no sort, filter, search or uploader', () => {
    const kept = { sort: 'name', region: 'EUROPE' };
    expect(restoredFilters(params(''), kept, false)).toEqual(kept);
    expect(restoredFilters(params('tab=resolved'), kept, true)).toEqual(kept);
    for (const q of ['sort=uploaded', 'order=asc', 'region=CIS', 'uploader=x', 'q=cat']) expect(restoredFilters(params(q), kept, false)).toBeNull();
    expect(hasExplicitFilters(params('page=2'))).toBe(false);
    expect(restoredFilters(params(''), {}, false)).toBeNull();
  });
  it('leaves the reviewed sort to the Resolved tab', () => {
    expect(restoredFilters(params(''), { sort: 'reviewed' }, false)).toBeNull();
    expect(restoredFilters(params(''), { sort: 'reviewed', region: 'CIS' }, false)).toEqual({ region: 'CIS' });
    expect(restoredFilters(params(''), { sort: 'reviewed' }, true)).toEqual({ sort: 'reviewed' });
  });
});
