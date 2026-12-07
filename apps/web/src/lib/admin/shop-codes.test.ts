import { describe, expect, it } from 'vitest';
import { noRenew, renewalApplies } from './shop-codes';
import { BATCH_STEPS, batchState, batchUsage, codeBits, codeShape, codesCsv, customCode, daysKind, daysProblem, daysText, firstBadStep, FORMAT_FIELDS, formatLine, givesText, shownProblems, stepOf } from './shop-codes';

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

describe('the two-step form', () => {
  const none = { name: null, days: null, gives: null, price: null, prefix: null, amount: null, uses: null, expires: null };
  it('puts what a code gives on the first step and its format, limits and dates on the second', () => {
    expect(['name', 'days', 'gives', 'price'].map(stepOf)).toEqual([0, 0, 0, 0]);
    expect(['own', 'prefix', 'amount', 'length', 'uses', 'maxUses', 'perAccount', 'starts', 'expires', 'note'].map(stepOf)).toEqual(Array(10).fill(1));
    // A field nobody listed is checked on the last step, never skipped.
    expect(stepOf('somethingNew')).toBe(BATCH_STEPS.length - 1);
  });
  it('shows a step’s mistakes only once that step was tried', () => {
    const all = { ...none, name: 'Enter a name.', amount: 'Enter between 1 and 1.000 codes.' };
    expect(shownProblems(all, [false, false])).toEqual(none);
    expect(shownProblems(all, [true, false])).toEqual({ ...none, name: 'Enter a name.' });
    expect(shownProblems(all, [true, true])).toEqual(all);
  });
  it('finds the first step with a mistake, looking no further than asked', () => {
    expect(firstBadStep(none)).toBe(-1);
    expect(firstBadStep({ ...none, uses: 'x' }, 0)).toBe(-1);
    expect(firstBadStep({ ...none, uses: 'x' })).toBe(1);
    expect(firstBadStep({ ...none, uses: 'x', gives: 'y' })).toBe(0);
  });
  it('sums the code format up in one line', () => {
    expect(formatLine(false, 'WIN-XXXX-XXXX', 1000, 8)).toBe('WIN-XXXX-XXXX · 1.000 codes · 39 random bits each');
    expect(formatLine(false, 'XXXX', 1, 8)).toBe('XXXX · 1 code · 39 random bits each');
    expect(formatLine(false, 'XXXX', Number.NaN, 0)).toBe('XXXX · 0 codes · 0 random bits each');
    expect(formatLine(true, 'SUMMER', 1, 12)).toBe('SUMMER · one code, typed by you');
    expect(FORMAT_FIELDS.every((f) => stepOf(f) === 1)).toBe(true);
  });
});

describe('subscription days', () => {
  it('a free trial takes at most 1.000 days unless the payment step is skipped', () => {
    expect(daysProblem(null, false)).toBeNull();
    expect(daysProblem(1000, false)).toBeNull();
    expect(daysProblem(1001, false)).toMatch(/at most 1\.000 days/);
    expect(daysProblem(1001, true)).toBeNull();
    expect(daysProblem(3650, true)).toBeNull();
    expect(daysProblem(3651, true)).toMatch(/1 to 3\.650/);
    expect(daysProblem(0, true)).toMatch(/1 to 3\.650/);
    expect(daysProblem(Number.NaN, false)).toMatch(/1 to 3\.650/);
  });
  it('tells a free trial from a batch with no checkout', () => {
    expect(daysKind({ subscriptionDays: 30 })).toBe('Free trial');
    expect(daysKind({ subscriptionDays: 30, skipCheckout: false, requiresCheckout: false })).toBe('Free trial');
    expect(daysKind({ subscriptionDays: 30, skipCheckout: true })).toBe('No checkout');
    expect(daysKind({ subscriptionDays: 30, requiresCheckout: true })).toBeNull();
    expect(daysKind({ subscriptionDays: null })).toBeNull();
    expect(daysKind({ skipCheckout: false })).toBeNull();
  });
});

describe('renewal after the trial', () => {
  it('applies only to free trials', () => {
    expect(renewalApplies(true, false, false)).toBe(true);
    expect(renewalApplies(false, false, false)).toBe(false);
    expect(renewalApplies(true, true, false)).toBe(false);
    expect(renewalApplies(true, false, true)).toBe(false);
  });
  it('flags a batch only when renewal is off and it is a trial', () => {
    expect(noRenew({ autoRenew: false, subscriptionDays: 30 })).toBe(true);
    expect(noRenew({ autoRenew: true, subscriptionDays: 30 })).toBe(false);
    expect(noRenew({ autoRenew: null, subscriptionDays: 30 })).toBe(false);
    expect(noRenew({ autoRenew: false, subscriptionDays: 30, skipCheckout: true })).toBe(false);
    expect(noRenew({ autoRenew: false, subscriptionDays: null })).toBe(false);
  });
});
