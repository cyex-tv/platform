import { describe, expect, it } from 'vitest';
import { capacityProblem, capacityValue, rangeHint, slotsLine, slotsNote, SUBSCRIPTION_OFFERED, unlockedHint, type CapacityRange } from './capacity';

const user: CapacityRange = { min: 1, max: 1000, ownerMax: 1000, used: 0, staff: false };
const holding: CapacityRange = { min: 24, max: 1000, ownerMax: 1000, used: 24, staff: false };
const subscriber: CapacityRange = { min: 1, max: 2500, ownerMax: 2500, used: 0, staff: false };
const staff: CapacityRange = { min: 1, max: 1_000_000, ownerMax: 1000, used: 0, staff: true };

describe('set capacity', () => {
  it('takes 1 to the owner’s limit for users', () => {
    expect(capacityProblem('1', user)).toBeNull();
    expect(capacityProblem('1000', user)).toBeNull();
    expect(capacityProblem('1.000', user)).toBeNull();
    expect(capacityProblem('0', user)).toBe('Must be at least 1.');
    expect(capacityProblem('1001', user)).toBe('Must be 1.000 or fewer.');
    expect(capacityProblem('', user)).toMatch(/number/);
    expect(capacityProblem('12a', user)).toMatch(/whole number/);
    expect(capacityProblem('-5', user)).toMatch(/whole number/);
  });

  it('a role limit raises it, staff go to a million', () => {
    expect(capacityProblem('2500', subscriber)).toBeNull();
    expect(capacityProblem('2501', subscriber)).toBe('Must be 2.500 or fewer.');
    expect(capacityProblem('1000000', staff)).toBeNull();
    expect(capacityProblem('1000001', staff)).toBe('Must be 1.000.000 or fewer.');
  });

  it('never goes below what the set holds', () => {
    expect(capacityProblem('23', holding)).toMatch(/This set has 24 emotes/);
    expect(capacityProblem('24', holding)).toBeNull();
  });

  it('reads dots as thousands marks', () => {
    expect(capacityValue('2.500')).toBe(2500);
    expect(capacityValue(' 12 ')).toBe(12);
    expect(capacityValue('x')).toBeNull();
  });

  it('says the range under the field', () => {
    expect(rangeHint(user)).toBe('1 to 1.000 slots.');
    expect(rangeHint(holding)).toBe('24 to 1.000 slots: it holds 24.');
    expect(rangeHint(staff)).toBe('1 to 1.000.000 slots. Staff override: above the owner limit of 1.000.');
  });

  it('tells the owner the slots their subscribed time unlocked', () => {
    expect(unlockedHint(null)).toBeNull();
    expect(unlockedHint(1000)).toBe('Subscribing adds 50 slots, and each subscribed month 50 more, up to 2.500.');
    expect(unlockedHint(1100)).toBe('You’ve unlocked 1.100 slots. Each subscribed month adds 50, up to 2.500.');
    expect(unlockedHint(2500)).toBe('You’ve unlocked 2.500 slots, the most.');
    expect(rangeHint({ ...user, max: 1100, ownerMax: 1100, unlocked: 1100 })).toBe('1 to 1.100 slots. You’ve unlocked 1.100 slots. Each subscribed month adds 50, up to 2.500.');
    // Staff changed the numbers (ADR 0103); slots kept from before stay above the most.
    expect(unlockedHint(1500, { base: 1500, step: 100, max: 3000 })).toBe('Subscribing adds 100 slots, and each subscribed month 100 more, up to 3.000.');
    expect(unlockedHint(2500, { base: 1000, step: 50, max: 2000 })).toBe('You’ve unlocked 2.500 slots, the most.');
    // A staff member's own set: both lines.
    expect(rangeHint({ ...staff, unlocked: 1100 })).toBe('1 to 1.000.000 slots. Staff override: above the owner limit of 1.000. You’ve unlocked 1.100 slots. Each subscribed month adds 50, up to 2.500.');
    expect(rangeHint(staff)).toBe('1 to 1.000.000 slots. Staff override: above the owner limit of 1.000.');
  });
});

describe('personal set slots', () => {
  it('reads "x of N slots"', () => {
    expect(slotsLine(2, 3)).toBe('2 of 3 slots');
    expect(slotsLine(5, 10)).toBe('5 of 10 slots');
  });
  it('says nothing more at the default while nothing is sold', () => {
    expect(SUBSCRIPTION_OFFERED).toBe(false);
    expect(slotsNote({ used: 1, capacity: 3, override: null })).toBeNull();
  });
  it('shows the subscriber upsell only when a subscription is offered, and not to subscribers', () => {
    expect(slotsNote({ used: 1, capacity: 3, override: null, offered: true })).toBe('Subscribers get 10 slots.');
    expect(slotsNote({ used: 1, capacity: 10, override: null, offered: true })).toBeNull();
  });
  it('says when staff set the number, and when the set is over its limit', () => {
    expect(slotsNote({ used: 1, capacity: 7, override: 7 })).toBe('Custom limit set by staff.');
    expect(slotsNote({ used: 5, capacity: 3, override: null })).toContain('Existing emotes stay');
  });
});
