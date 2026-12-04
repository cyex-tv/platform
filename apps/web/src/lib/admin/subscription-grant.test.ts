import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { grantDays, grantMessage } from './subscription-grant';

describe('grantDays', () => {
  it('takes 1 to 3.650, plain or with the site’s dot', () => {
    expect(grantDays('30')).toBe(30);
    expect(grantDays(' 3650 ')).toBe(3650);
    expect(grantDays('3.650')).toBe(3650);
    expect(grantDays('1')).toBe(1);
  });
  it('refuses the rest', () => {
    for (const v of ['', '0', '3651', '-5', '1.5', 'ten', '1,5']) expect(grantDays(v), v).toBeNull();
  });
});

describe('grantMessage', () => {
  const e = (code: string, message = 'server words') => new ApiError(message, code);
  it('says why a grant was refused', () => {
    expect(grantMessage(e('bad_days'))).toBe('Enter 1 to 3.650 days.');
    expect(grantMessage(e('bad_reason'))).toMatch(/1 and 500 characters/);
    expect(grantMessage(e('not_found'))).toMatch(/wasn’t found/);
    expect(grantMessage(e('forbidden'))).toMatch(/permission/);
    expect(grantMessage(e('subscription_limit_reached'))).toMatch(/most time/);
  });
  it('falls back to the server’s words, or a plain sentence', () => {
    expect(grantMessage(e('something_else', 'Polar is on fire'))).toBe('Polar is on fire');
    expect(grantMessage(new Error('x'))).toBe('Something went wrong. Nothing was changed.');
  });
});
