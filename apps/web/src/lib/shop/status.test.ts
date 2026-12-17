// The shop banner's dismissal cookie (ADR 0076): what it holds, what it reads back, and when a
// banner counts as closed.
import { describe, expect, it } from 'vitest';
import { BANNER_COOKIE, bannerClosed, bannerCookie, readBannerCookie } from './status';

describe('the shop banner cookie', () => {
  it('holds the closed version for the shop pages only, for a year', () => {
    expect(bannerCookie(3, false)).toBe(`${BANNER_COOKIE}=3; Path=/shop; Max-Age=31536000; SameSite=Lax`);
    expect(bannerCookie(3, true)).toMatch(/; Secure$/);
  });

  it('reads back plain versions only', () => {
    expect(readBannerCookie('7')).toBe(7);
    for (const raw of [undefined, null, '', '-1', '1.5', 'abc', '1234567890', ' 2']) expect(readBannerCookie(raw)).toBeNull();
  });

  it('counts a banner closed up to the version that was closed, so a changed one shows again', () => {
    expect(bannerClosed(2, null)).toBe(false);
    expect(bannerClosed(2, 2)).toBe(true);
    expect(bannerClosed(2, 3)).toBe(true);
    expect(bannerClosed(3, 2)).toBe(false);
  });
});
