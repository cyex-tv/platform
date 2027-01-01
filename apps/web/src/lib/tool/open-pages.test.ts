import { describe, expect, it } from 'vitest';
import { openSignedOut } from './open-pages';

const at = (path: string) => openSignedOut(new URL(path, 'https://cyex.tv'));

describe('the account pages that open signed out', () => {
  it('only the subscription page, plain or with a tracking address', () => {
    expect(at('/me/subscription')).toBe(true);
    expect(at('/me/subscription/')).toBe(true);
    expect(at('/me/subscription?utm_source=x')).toBe(true);
  });
  it('not when it comes back from a payment or opens the gift', () => {
    for (const q of ['checkout=1', 'moved', 'gift=1', 'give', 'campaign=1']) expect(at(`/me/subscription?${q}`)).toBe(false);
  });
  it('no other page, whatever its address looks like', () => {
    for (const p of ['/me', '/me/settings', '/me/settings/billing', '/me/subscriptions', '/me/subscription/x', '/me/subscription%2f..%2fsettings', '/admin', '/admin?next=/me/subscription', '//me/subscription/../settings', '/ME/subscription'])
      expect(at(p), p).toBe(false);
  });
});
