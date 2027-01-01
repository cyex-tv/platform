import { describe, expect, it } from 'vitest';
import { describe as say, pictureOf } from './notifications';

const body = (o: object) => JSON.stringify(o);
/** The names come wrapped in direction marks; the words are what is checked. */
const plain = (s: string) => s.replace(/[⁦-⁩]/g, '');

describe('subscription notifications', () => {
  it('names the giver, the length and when the time runs until', () => {
    const line = say('subscription.gift_received', body({ kind: 'month', from: { id: 'u1', display_name: 'Ana' }, ends_at: '2026-12-31T12:00:00Z' }));
    expect(plain(line.text)).toMatch(/^Ana gifted you 1 month\. Runs until 2026\/12\/\d\d\.$/);
    expect(line.icon).toBe('gift');
    expect(line.href).toBe('/me/subscription');
  });
  it('never names anyone for an anonymous gift', () => {
    const line = say('subscription.gift_received', body({ kind: 'YEAR', from: null }));
    expect(line.text).toBe('Someone gifted you 1 year.');
    expect(pictureOf('subscription.gift_received', body({ kind: 'year', from: null }))).toBeUndefined();
  });
  it('shows the giver’s picture when there is one', () => {
    expect(pictureOf('subscription.gift_received', body({ kind: 'month', from: { id: 'u1', display_name: 'Ana' } }))).toEqual({ kind: 'person', id: 'u1' });
  });
  it('says a refunded gift was taken back', () => {
    const line = say('subscription.gift_revoked', body({ kind: 'month' }));
    expect(line.text).toBe('A gifted subscription (1 month) was taken back after a refund.');
    expect(line.href).toBe('/me/subscription');
  });
  it('says how many days an order gave, who gave them, and when a refund took them', () => {
    const own = say('subscription.days_added', body({ days: 30, ends_at: '2027-03-05T12:00:00Z' }));
    expect(own.text).toMatch(/^You got 30 days of subscription\. Everything you have runs until 2027\/03\/05\.$/);
    expect(own.href).toBe('/me/subscription');
    expect(say('subscription.days_added', body({ days: 1 })).text).toBe('You got 1 day of subscription.');
    expect(say('subscription.days_removed', body({ days: 7 })).text).toBe('7 subscription days were taken back after a refund.');
    expect(say('subscription.days_added', 'nope').text).toBe('You got subscription days.');
    expect(say('subscription.days_removed', body({ days: '<b>' })).text).toBe('Subscription days were taken back after a refund.');
  });
  it('survives a broken payload', () => {
    expect(say('subscription.gift_received', 'nope').text).toContain('Someone gifted you');
  });
});
