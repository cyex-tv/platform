import { describe, expect, it } from 'vitest';
import { FIELD_OF, creatorProblems, type CreatorForm } from './creator-problems';

const NOW = Date.parse('2026-06-01T12:00:00');
const form = (o: Partial<CreatorForm> = {}): CreatorForm => ({
  own: false, custom: '', prefixOn: false, prefix: '', length: 8, amount: '1', rows: ['item'], days: '', daysValue: null, skipNow: false,
  itemId: 'I1', badgeIds: [], paintIds: [], eventIds: [], startsOn: false, starts: '', expiresOn: false, expires: '',
  uses: '1', maxOn: false, maxUses: '', perOn: true, perAccount: '1', name: 'Giveaway', note: '', ...o,
});
const bad = (o: Partial<CreatorForm>) => Object.entries(creatorProblems(form(o), NOW)).filter(([, v]) => v).map(([k]) => k);

describe('creatorProblems', () => {
  it('a complete form has no problems', () => {
    expect(bad({})).toEqual([]);
  });
  it('asks for what the code gives, a name and a pick for each row', () => {
    expect(bad({ rows: [], name: ' ' })).toEqual(['gives', 'name']);
    expect(bad({ rows: ['item', 'cosmetics', 'events'], itemId: '' })).toEqual(['item', 'cosmetics', 'events']);
  });
  it('checks the amount, the limits', () => {
    expect(bad({ amount: '1001' })).toEqual(['amount']);
    expect(bad({ amount: '2', maxOn: true, maxUses: '' })).toEqual(['maxUses']);
    expect(bad({ amount: '2', perOn: true, perAccount: '1001' })).toEqual(['perAccount']);
    // Hidden for a single code.
    expect(bad({ maxOn: true, maxUses: '', perAccount: '1001' })).toEqual([]);
  });
  it('a start in the past and an expiry before the start are mistakes', () => {
    expect(bad({ startsOn: true, starts: '2026-05-01T10:00' })).toEqual(['starts']);
    expect(bad({ startsOn: true, starts: '2026-07-02T10:00', expiresOn: true, expires: '2026-07-01T10:00' })).toEqual(['expires']);
  });
  it('names a field for every problem', () => {
    expect(Object.keys(FIELD_OF).sort()).toEqual(Object.keys(creatorProblems(form(), NOW)).sort());
  });
});
