import { describe, expect, it } from 'vitest';
import { noRenew, renewalApplies } from './shop-codes';
import { batchState, batchUsage, clampLength, codeBits, defaultLength, codeGroups, codesCsv, customCode, customProblem, daysKind, daysProblem, daysText, exampleCode, givesText, prefixProblem, redeemLink } from './shop-codes';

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
  it('counts used and left', () => expect(batchUsage({ codeCount: 10, usesPerCode: 2, redemptions: 5 })).toEqual({ total: 20, used: 5, left: 15, unlimited: false }));
  it('never goes below zero', () => expect(batchUsage({ codeCount: 1, usesPerCode: 1, redemptions: 3 }).left).toBe(0));
  it('a total limit caps it', () => expect(batchUsage({ codeCount: 1, usesPerCode: 500, redemptions: 3, maxUses: 100 })).toEqual({ total: 100, used: 3, left: 97, unlimited: false }));
  it('the most uses there are count as unlimited, unless a total limit ends them', () => {
    expect(batchUsage({ codeCount: 1, usesPerCode: 1_000_000, redemptions: 3 }).unlimited).toBe(true);
    expect(batchUsage({ codeCount: 1, usesPerCode: 1_000_000, redemptions: 3, maxUses: 50 })).toMatchObject({ total: 50, unlimited: false });
  });
});

describe('the generator', () => {
  it('makes examples of one string, 6 to 12 characters, from the readable alphabet', () => {
    for (let n = 6; n <= 12; n++) {
      const c = exampleCode('', n);
      expect(c).toMatch(new RegExp(`^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{${n}}$`));
    }
    const g = exampleCode('gift', 10);
    expect(g).toHaveLength(10);
    expect(g.startsWith('GIFT')).toBe(true);
    // Bytes of 248 and over are drawn again.
    let calls = 0;
    const bytes = (out: Uint8Array<ArrayBuffer>) => out.fill(calls++ === 0 ? 255 : 0);
    expect(exampleCode('', 6, bytes)).toBe('AAAAAA');
  });
  it('keeps the length between 6 and 12', () => {
    expect([clampLength(2), clampLength(9.4), clampLength(40), clampLength(Number.NaN)]).toEqual([6, 9, 12, 10]);
    // As the API: 10 without a prefix, else the prefix and 8 random characters, up to 12.
    expect([defaultLength(0), defaultLength(2), defaultLength(4), defaultLength(6)]).toEqual([10, 10, 12, 12]);
  });
  it('groups a code only for reading it', () => {
    expect(codeGroups('ABCDEFGHJK')).toEqual(['ABCDE', 'FGHJK']);
    expect(codeGroups('ABCDEFGHJKMN')).toEqual(['ABCD', 'EFGH', 'JKMN']);
    expect(codeGroups('ABCDEF')).toEqual(['ABC', 'DEF']);
  });
  it('counts random bits after the prefix', () => {
    expect(codeBits(10)).toBe(49);
    expect(codeBits(10, 4)).toBe(29);
  });
  it('checks custom codes: 6 to 12 letters and digits, one string', () => {
    expect(customCode(' spring26 ')).toBe('SPRING26');
    for (const bad of ['abcde', 'has space', 'stream-2026', 'a_b_c_d', 'x'.repeat(13)]) expect(customCode(bad)).toBeNull();
    expect(customProblem('stream-2026')).toMatch(/spaces and dashes/);
    expect(customProblem('ab$cdef')).toMatch(/Take out “\$”/);
    expect(customProblem('abc')).toMatch(/at least 6/);
    expect(customProblem('abc', true)).toBeNull();
    expect(customProblem('', true)).toBeNull();
    expect(customProblem('x'.repeat(13), true)).toMatch(/12 characters or shorter/);
    expect(customProblem('SPRING26')).toBeNull();
  });
  it('checks a prefix against the length', () => {
    expect(prefixProblem('gift', 10)).toBeNull();
    expect(prefixProblem('gift', 9)).toMatch(/10 characters or longer/);
    expect(prefixProblem('abcdefg', 12)).toMatch(/6 characters/);
    expect(prefixProblem('a-b', 12)).toMatch(/letters and digits/);
  });
  it('builds the share link on the site address', () => {
    expect(redeemLink('K7PX2QMWRT', 'https://cyex.tv/')).toBe('https://cyex.tv/redeem?code=K7PX2QMWRT');
    expect(redeemLink('OLD-CODE 1', 'http://localhost:5291')).toBe('http://localhost:5291/redeem?code=OLD-CODE%201');
    expect(redeemLink('ABCDEF')).toMatch(/^https?:\/\/[^/]+\/redeem\?code=ABCDEF$/);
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
      { id: 'B1', name: 'Launch, "big"', usesPerCode: 1, eventIds: [], badgeIds: [1], paintIds: [], expiresAt: '2027-01-01T00:00:00Z' },
      ['GW-AAAA', '=SUM(1)'],
    );
    const lines = csv.trimEnd().split('\r\n');
    expect(lines[0]).toBe('code,batch,batch_id,gives,uses_per_code,starts_at,expires_at');
    expect(lines[1]).toBe('GW-AAAA,"Launch, ""big""",B1,1 badge,1,,2027-01-01T00:00:00Z');
    expect(lines[2].startsWith("'=SUM(1)")).toBe(true);
    expect(lines).toHaveLength(3);
  });
});

describe('subscription days', () => {
  it('a free trial takes at most 730 days unless the payment step is skipped', () => {
    expect(daysProblem(null, false)).toBeNull();
    expect(daysProblem(730, false)).toBeNull();
    expect(daysProblem(731, false)).toMatch(/at most 730 days/);
    expect(daysProblem(1001, true)).toBeNull();
    expect(daysProblem(3650, true)).toBeNull();
    expect(daysProblem(3651, true)).toMatch(/1 to 3\.650/);
    expect(daysProblem(0, true)).toMatch(/1 to 3\.650/);
    expect(daysProblem(Number.NaN, false)).toMatch(/1 to 3\.650/);
  });
  it('tells a free trial from a batch with no checkout', () => {
    expect(daysKind({ subscriptionDays: 30 })).toBe('Free trial');
    expect(daysKind({ subscriptionDays: 30, skipCheckout: false })).toBe('Free trial');
    expect(daysKind({ subscriptionDays: 30, skipCheckout: true })).toBe('No checkout');
    expect(daysKind({ subscriptionDays: null })).toBeNull();
    expect(daysKind({ skipCheckout: false })).toBeNull();
  });
});

describe('renewal after the trial', () => {
  it('applies only to free trials', () => {
    expect(renewalApplies(true, false)).toBe(true);
    expect(renewalApplies(false, false)).toBe(false);
    expect(renewalApplies(true, true)).toBe(false);
  });
  it('flags a batch only when renewal is off and it is a trial', () => {
    expect(noRenew({ autoRenew: false, subscriptionDays: 30 })).toBe(true);
    expect(noRenew({ autoRenew: true, subscriptionDays: 30 })).toBe(false);
    expect(noRenew({ autoRenew: null, subscriptionDays: 30 })).toBe(false);
    expect(noRenew({ autoRenew: false, subscriptionDays: 30, skipCheckout: true })).toBe(false);
    expect(noRenew({ autoRenew: false, subscriptionDays: null })).toBe(false);
  });
});
