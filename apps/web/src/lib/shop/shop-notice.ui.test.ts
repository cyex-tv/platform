// The top of the shop (ADR 0076): the paused notice can't be closed; the banner closes with ×,
// remembers its version in a cookie, and a closed version stays hidden while a newer one shows.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ShopBannerFieldsFragment } from '$lib/gql/graphql';
import ShopNotice from './ShopNotice.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const banner = (over: Partial<ShopBannerFieldsFragment> = {}) =>
  ({ text: 'Winter paints are 20% off', linkUrl: '/shop?tab=paints', tone: 'WARNING', version: 3, enabled: true, startsAt: null, endsAt: null, ...over }) as ShopBannerFieldsFragment;

afterEach(() => {
  document.cookie = 'cyexShopBanner=; Path=/shop; Max-Age=0';
});

describe('the shop notices', () => {
  it('shows the paused notice with no way to close it', () => {
    render(ShopNotice, { paused: true, banner: null, closed: null });
    expect(screen.getByTestId('shop-paused').textContent).toContain('The shop is paused.');
    expect(screen.queryByRole('button', { name: 'Dismiss shop news' })).toBeNull();
  });

  it('closes the banner and remembers its version in the cookie', async () => {
    const set = vi.spyOn(Document.prototype, 'cookie', 'set');
    render(ShopNotice, { paused: false, banner: banner(), closed: null });
    expect(screen.getByRole('link', { name: /Learn more/ }).getAttribute('href')).toBe('/shop?tab=paints');
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss shop news' }));
    expect(set).toHaveBeenCalledWith(expect.stringMatching(/^cyexShopBanner=3; Path=\/shop;/));
    set.mockRestore();
  });

  it('keeps a closed version hidden and shows a newer one', () => {
    const { unmount } = render(ShopNotice, { paused: false, banner: banner(), closed: 3 });
    expect(screen.queryByTestId('shop-banner')).toBeNull();
    unmount();
    render(ShopNotice, { paused: false, banner: banner({ version: 4 }), closed: 3 });
    expect(screen.getByTestId('shop-banner')).toBeTruthy();
  });

  it('has no close button in the admin preview', () => {
    render(ShopNotice, { paused: false, banner: banner(), closed: null, preview: true });
    expect(screen.queryByRole('button', { name: 'Dismiss shop news' })).toBeNull();
  });
});
