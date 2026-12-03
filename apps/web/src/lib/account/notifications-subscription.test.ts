import { describe, expect, it } from 'vitest';
import { describe as say, pictureOf } from './notifications';

const body = (o: object) => JSON.stringify(o);
/** The names come wrapped in direction marks; the words are what is checked. */
const plain = (s: string) => s.replace(/[⁦-⁩]/g, '');

describe('subscription notifications', () => {
  it('names the giver, the length and when the time runs until', () => {
    const line = say('subscription.gift_received', body({ kind: 'month', from: { id: 'u1', display_name: 'Ana' }, ends_at: '2026-12-31T12:00:00Z' }));
    expect(plain(line.text)).toMatch(/^Ana gifted you 1 month of subscription\. Your subscription runs until 2026\/12\/\d\d\.$/);
    expect(line.icon).toBe('gift');
    expect(line.href).toBe('/me/subscription');
  });
  it('never names anyone for an anonymous gift', () => {
    const line = say('subscription.gift_received', body({ kind: 'YEAR', from: null }));
    expect(line.text).toBe('Someone gifted you 1 year of subscription.');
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
  it('survives a broken payload', () => {
    expect(say('subscription.gift_received', 'nope').text).toContain('Someone gifted you');
  });
});
