// /redeem?code=XXXX, a shared code link (ADR 0059): the code goes into sessionStorage and out of the address at
// once, fills the field, and nothing is redeemed until Redeem is pressed. Signing in comes back to plain /redeem
// and the field fills again from storage; a redeem that worked forgets it.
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
// The page reads the link's code once the router is ready (afterNavigate), here at once.
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: (fn: () => void) => fn(), replaceState: (...a: unknown[]) => replaceState(...a) }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadOwned: vi.fn().mockResolvedValue(undefined) }));

const KEY = 'cyexRedeemCode';
const signedIn = { me: { id: 'U1' } };
const gave = { ...signedIn, redeemCode: { name: 'Stream drop', badges: [], paints: [], subscriptionDays: 7, subscriptionEndsAt: '2026-12-14T12:00:00Z', checkout: null } };
const field = () => screen.getByLabelText('Code') as HTMLInputElement;

beforeEach(() => {
  gql.mockReset().mockResolvedValue(gave);
  replaceState.mockReset();
  sessionStorage.clear();
  pageUrl.url = new URL('http://localhost/redeem?code=k7px2qmwrt&from=chat');
  Object.assign(session, { me: { id: 'U1', identities: [{ displayName: 'quietoak' }] }, known: true });
});

describe('a shared code link', () => {
  it('fills the field like a typed code, keeps it for the tab and takes it out of the address, redeeming nothing', async () => {
    render(Page);
    await vi.waitFor(() => expect(field().value).toBe('K7PX2QMWRT'));
    expect(sessionStorage.getItem(KEY)).toBe('K7PX2QMWRT');
    await vi.waitFor(() => expect(replaceState).toHaveBeenCalledTimes(1));
    expect(String(replaceState.mock.calls[0][0])).toBe('http://localhost/redeem?from=chat');
    await new Promise((r) => setTimeout(r, 20));
    expect(gql).not.toHaveBeenCalled();
  });

  it('a dashed code from an older link is tidied the same way', async () => {
    pageUrl.url = new URL('http://localhost/redeem?code=gift%20k7px-2qmw');
    render(Page);
    await vi.waitFor(() => expect(field().value).toBe('GIFT-K7PX-2QMW'));
  });

  it('Redeem sends it and a redeem that worked forgets the kept code', async () => {
    render(Page);
    await vi.waitFor(() => expect(field().value).toBe('K7PX2QMWRT'));
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    await vi.waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ code: 'K7PX2QMWRT' })));
    await vi.waitFor(() => expect(sessionStorage.getItem(KEY)).toBeNull());
  });

  it('an invalid or used code shows the usual error and the code stays kept', async () => {
    gql.mockReset().mockResolvedValueOnce(signedIn).mockRejectedValue(new ApiError('nope', 'code_used_up'));
    render(Page);
    await vi.waitFor(() => expect(field().value).toBe('K7PX2QMWRT'));
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    expect(await screen.findByText('This code has already been used as often as it can be.')).toBeTruthy();
    expect(sessionStorage.getItem(KEY)).toBe('K7PX2QMWRT');
    expect(field().value).toBe('K7PX2QMWRT');
  });

  it('signed out, Sign in goes back to plain /redeem, and the kept code fills the field on return', async () => {
    Object.assign(session, { me: null, known: true });
    const first = render(Page);
    await vi.waitFor(() => expect(sessionStorage.getItem(KEY)).toBe('K7PX2QMWRT'));
    expect(screen.getByRole('link', { name: 'Sign in' }).getAttribute('href')).toBe('/signin?back=%2Fredeem');
    expect(gql).not.toHaveBeenCalled();
    first.unmount();
    // Back from the sign-in: plain /redeem, signed in.
    pageUrl.url = new URL('http://localhost/redeem');
    Object.assign(session, { me: { id: 'U1', identities: [{ displayName: 'quietoak' }] }, known: true });
    replaceState.mockReset();
    render(Page);
    await vi.waitFor(() => expect(field().value).toBe('K7PX2QMWRT'));
    expect(replaceState).not.toHaveBeenCalled();
    expect(gql).not.toHaveBeenCalled();
  });

  it('without a code or a kept one the page is as before', () => {
    pageUrl.url = new URL('http://localhost/redeem');
    render(Page);
    expect(field().value).toBe('');
    expect(replaceState).not.toHaveBeenCalled();
  });
});
