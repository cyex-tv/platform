import { describe, expect, it } from 'vitest';
import { batchState, batchUsage, codeBits, codeShape, codesCsv, customCode, daysText, givesText } from './shop-codes';

const now = Date.parse('2026-11-21T12:00:00Z');

describe('batchState', () => {
  it('is active without an end or a switch-off', () => expect(batchState({}, now)).toBe('Active'));
  it('is expired after its end', () => expect(batchState({ expiresAt: '2026-11-20T00:00:00Z' }, now)).toBe('Expired'));
  it('is active before its end', () => expect(batchState({ expiresAt: '2026-12-01T00:00:00Z' }, now)).toBe('Active'));
  it('disabled wins over expired', () => expect(batchState({ expiresAt: '2026-11-20T00:00:00Z', disabledAt: '2026-11-19T00:00:00Z' }, now)).toBe('Disabled'));
  it('takes the API status', () => {
    expect(batchState({ status: 'SCHEDULED' }, now)).toBe('Scheduled');
    expect(batchState({ status: 'USED_UP' }, now)).toBe('Used up');
  });
});

describe('batchUsage', () => {
  it('counts used and left', () => expect(batchUsage({ codeCount: 10, usesPerCode: 2, redemptions: 5 })).toEqual({ total: 20, used: 5, left: 15 }));
  it('never goes below zero', () => expect(batchUsage({ codeCount: 1, usesPerCode: 1, redemptions: 3 }).left).toBe(0));
  it('a total limit caps it', () => expect(batchUsage({ codeCount: 1, usesPerCode: 500, redemptions: 3, maxUses: 100 })).toEqual({ total: 100, used: 3, left: 97 }));
});

describe('the generator', () => {
  it('shows the shape', () => {
    expect(codeShape('gift', 12)).toBe('GIFT-XXXX-XXXX-XXXX');
    expect(codeShape('', 10)).toBe('XXXX-XXXX-XX');
  });
  it('counts bits', () => expect(codeBits(12)).toBe(59));
  it('checks custom codes', () => {
    expect(customCode(' stream-2026 ')).toBe('STREAM-2026');
    for (const bad of ['abc', 'has space', 'a_b_c_d', 'x'.repeat(33), '----a']) expect(customCode(bad)).toBeNull();
  });
  it('says days', () => expect([daysText(1), daysText(30)]).toEqual(['1 day', '30 days']));
});

describe('what a code gives', () => {
  it('lists it', () => {
    expect(givesText({ itemName: 'Pack', eventIds: [], badgeIds: [1, 2], paintIds: [], subscriptionDays: 30 })).toBe('Pack + 2 badges + 30 days of subscription');
    expect(givesText({ eventIds: [], badgeIds: [], paintIds: [] })).toBe('Nothing');
  });
});

describe('codesCsv', () => {
  it('has a row per code, quoted where needed and safe for spreadsheets', () => {
    const csv = codesCsv(
      { id: 'B1', name: 'Launch, "big"', usesPerCode: 1, eventIds: [], badgeIds: [1], paintIds: [], expiresAt: '2027-01-01T00:00:00Z', requiresCheckout: true },
      ['GW-AAAA', '=SUM(1)'],
    );
    const lines = csv.trimEnd().split('\r\n');
    expect(lines[0]).toBe('code,batch,batch_id,gives,uses_per_code,starts_at,expires_at,checkout');
    expect(lines[1]).toBe('GW-AAAA,"Launch, ""big""",B1,1 badge,1,,2027-01-01T00:00:00Z,yes');
    expect(lines[2].startsWith("'=SUM(1)")).toBe(true);
    expect(lines).toHaveLength(3);
  });
});
