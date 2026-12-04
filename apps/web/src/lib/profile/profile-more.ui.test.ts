// The profile's More menu (ADR 0054): there only on someone else's profile that shows a custom picture.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/users/A') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', () => ({ session: { known: true, failed: false, me: { id: 'M' } } }));

import ProfileMore from './ProfileMore.svelte';

describe('profile more menu', () => {
  it('renders nothing on your own profile or without a custom picture', () => {
    render(ProfileMore, { accountId: 'A', name: 'quietoak', picture: true, mine: true });
    expect(screen.queryByRole('button', { name: /more/i })).toBeNull();
  });
  it('renders nothing without a custom picture', () => {
    render(ProfileMore, { accountId: 'A', name: 'quietoak', picture: false, mine: false });
    expect(screen.queryByRole('button', { name: /more/i })).toBeNull();
  });
  it('opens the report form from the menu', async () => {
    render(ProfileMore, { accountId: 'A', name: 'quietoak', picture: true, mine: false });
    await fireEvent.click(screen.getByRole('button', { name: /more/i }));
    await fireEvent.click(await screen.findByRole('button', { name: /Report profile picture/ }));
    expect(await screen.findByRole('textbox')).toBeTruthy();
  });
});
