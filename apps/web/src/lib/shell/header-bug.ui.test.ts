// The header's "Report a bug" (ADR 0062): an icon button next to the theme toggle with its name and
// tooltip; signed in it opens the bug report dialog, signed out the sign-in pop-up (back to this page);
// the phone menu lists it too.
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import AppHeader from './AppHeader.svelte';
import AccountLinks from './AccountLinks.svelte';
import { bugReport, closeBugReport } from './bug-report.svelte';
import { signin } from './signin.svelte';
import { session } from '$lib/tool/session.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search?q=cat'), data: {} }, navigating: { to: null } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: () => new Promise(() => {}), onSignedOut: () => () => {} }));

const out = () => {
  session.me = null;
  session.known = true;
};
const signedIn = () => {
  session.me = { id: 'ME', identities: [{ platform: 'TWITCH', displayName: 'me', login: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
  session.known = true;
};

beforeEach(() => {
  closeBugReport();
  signin.open = false;
  signedIn();
});

describe('the header’s Report a bug', () => {
  it('is an icon button with its name, next to the theme toggle', () => {
    render(AppHeader);
    const bug = screen.getByTestId('header-bug');
    expect(bug.tagName).toBe('BUTTON');
    expect(bug.getAttribute('aria-label')).toBe('Report a bug');
    expect(bug.textContent?.trim()).toBe('');
    const theme = screen.getByRole('button', { name: /Switch to (dark|light) theme/ });
    expect(bug.nextElementSibling).toBe(theme);
  });

  it('opens the bug report dialog when signed in', async () => {
    const user = userEvent.setup();
    render(AppHeader);
    await user.click(screen.getByTestId('header-bug'));
    expect(bugReport.open).toBe(true);
    expect(signin.open).toBe(false);
  });

  it('opens the sign-in pop-up, back to this page, when signed out', async () => {
    out();
    const user = userEvent.setup();
    render(AppHeader);
    await user.click(screen.getByTestId('header-bug'));
    expect(bugReport.open).toBe(false);
    expect(signin).toMatchObject({ open: true, back: '/search?q=cat' });
  });
});

describe('the phone menu', () => {
  it('lists Report a bug as a row, signed in or out, and it opens the same things', async () => {
    const user = userEvent.setup();
    const onpick = vi.fn();
    const r = render(AccountLinks, { touch: true, onpick });
    await user.click(screen.getByRole('button', { name: 'Report a bug' }));
    expect(onpick).toHaveBeenCalled();
    expect(bugReport.open).toBe(true);
    r.unmount();
    closeBugReport();
    out();
    render(AccountLinks, { touch: true });
    await user.click(screen.getByRole('button', { name: 'Report a bug' }));
    expect(signin.open).toBe(true);
  });

  it('is not in the desktop account menu', () => {
    render(AccountLinks, {});
    expect(screen.queryByRole('button', { name: 'Report a bug' })).toBeNull();
  });
});
