// A user's uploads in the admin: five whole rows at a time, and each emote opens its own page.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import AccountUploads from './AccountUploads.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/admin/users/U1/content') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const emote = (n: number) => ({ id: `E${n}`, name: `e${n}`, host: '', animated: false, files: [], state: 'APPROVED', createdAt: '2026-12-01T00:00:00Z', channelCount: 0 });

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (_: unknown, v: { perPage: number; after: string | null }) => {
    const from = Number(v.after ?? 0);
    const items = Array.from({ length: Math.min(v.perPage, 137 - from) }, (_, i) => emote(from + i + 1));
    return { accountEmotes: { items, total: 137, next: from + items.length < 137 ? String(from + items.length) : null } };
  });
});

const cells = () => screen.getByRole('list', { name: 'Uploads' }).querySelectorAll(':scope > li').length;

it('loads five whole rows of the columns that fit, and five more', async () => {
  const width = vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1200);
  try {
    render(AccountUploads, { accountId: 'U1' });
    await waitFor(() => expect(cells()).toBe(35)); // 7 columns of 150px
    // Wider now (11 columns): the last row is filled too.
    width.mockReturnValue(1700);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Show more' }));
    await waitFor(() => expect(cells()).toBe(88));
    expect(cells() % 11).toBe(0);
  } finally {
    width.mockRestore();
  }
});

it('opens the emote’s own page', async () => {
  render(AccountUploads, { accountId: 'U1' });
  expect((await screen.findByRole('link', { name: 'e1' })).getAttribute('href')).toBe('/emotes/E1');
});
