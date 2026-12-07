// /redeem?code=XXXX, a shared code link (ADR 0059): the field is filled, nothing is redeemed until
// Redeem is pressed, signing in comes back to the same link, and a redeem that worked takes the code
// out of the address.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';

const { gql, replaceState, pageUrl } = vi.hoisted(() => ({
  gql: vi.fn(),
  replaceState: vi.fn(),
  pageUrl: { url: new URL('http://localhost/redeem'), state: {} },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: pageUrl }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: (...a: unknown[]) => replaceState(...a) }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadOwned: vi.fn().mockResolvedValue(undefined) }));

const gave = { redeemCode: { name: 'Stream drop', badges: [], paints: [], subscriptionDays: 7, subscriptionEndsAt: '2026-12-14T12:00:00Z', checkout: null } };

beforeEach(() => {
  gql.mockReset().mockResolvedValue(gave);
  replaceState.mockReset();
  pageUrl.url = new URL('http://localhost/redeem?code=k7px2qmwrt&from=chat');
  Object.assign(session, { me: { id: 'U1', identities: [{ displayName: 'quietoak' }] }, known: true });
});

describe('a shared code link', () => {
  it('fills the field like a typed code and redeems nothing on its own', async () => {
    render(Page);
    expect((screen.getByLabelText('Code') as HTMLInputElement).value).toBe('K7PX2QMWRT');
    await new Promise((r) => setTimeout(r, 20));
    expect(gql).not.toHaveBeenCalled();
    expect(replaceState).not.toHaveBeenCalled();
  });

  it('a dashed code from an older link is tidied the same way', () => {
    pageUrl.url = new URL('http://localhost/redeem?code=gift%20k7px-2qmw');
    render(Page);
    expect((screen.getByLabelText('Code') as HTMLInputElement).value).toBe('GIFT-K7PX-2QMW');
  });

  it('Redeem sends it, then takes the code out of the address and keeps the rest', async () => {
    render(Page);
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    await screen.findByText('Added to your account', { exact: false });
    expect(gql).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ code: 'K7PX2QMWRT' }));
    expect(replaceState).toHaveBeenCalledTimes(1);
    expect(String(replaceState.mock.calls[0][0])).toBe('http://localhost/redeem?from=chat');
  });

  it('an invalid or used code shows the usual error and the link stays', async () => {
    gql.mockReset().mockRejectedValue(new ApiError('nope', 'code_used_up'));
    render(Page);
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    expect(await screen.findByText('This code has reached its redemption limit.')).toBeTruthy();
    expect(replaceState).not.toHaveBeenCalled();
    expect((screen.getByLabelText('Code') as HTMLInputElement).value).toBe('K7PX2QMWRT');
  });

  it('signed out, Sign in comes back to the same link with the code', () => {
    Object.assign(session, { me: null, known: true });
    render(Page);
    const href = screen.getByRole('link', { name: 'Sign in' }).getAttribute('href')!;
    expect(href).toBe('/signin?back=%2Fredeem%3Fcode%3Dk7px2qmwrt');
    expect(decodeURIComponent(href.split('back=')[1])).toBe('/redeem?code=k7px2qmwrt');
    expect(gql).not.toHaveBeenCalled();
  });

  it('without a code the page is as before', () => {
    pageUrl.url = new URL('http://localhost/redeem');
    Object.assign(session, { me: null, known: true });
    render(Page);
    expect(screen.getByRole('link', { name: 'Sign in' }).getAttribute('href')).toBe('/signin?back=%2Fredeem');
  });
});
