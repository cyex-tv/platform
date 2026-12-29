// The reports about an account, on its staff page: what became of each, in the word that fits.
import { render, screen, within } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import AccountReports from './AccountReports.svelte';

const emote = (id: string, name: string, state: string, deleted: { at: string } | null = null) => ({
  id, name, state, processing: 'READY', animated: false, tags: [], host: `https://cdn.example/${id}`, createdAt: '2026-12-01T12:00:00Z', channelCount: 0, visibility: 'UNLISTED',
  approvals: { publicListing: 'DENIED', personalUse: 'DENIED', listingRequested: true }, flags: { zeroWidth: false, private: false, wide: false }, deleted, files: [], owner: null,
});
const report = (id: string, about: ReturnType<typeof emote> | null, state = 'ACTIONED') => ({ id, kind: 'EMOTE', reason: 'Bad.', reporterId: null, state, resolution: null, createdAt: '2026-12-20T10:00:00Z', resolvedAt: null, emote: about, picture: null, offlineScreen: null });

it('an emote that was rejected or deleted alone isn’t called taken down', async () => {
  gql.mockResolvedValue({
    accountReports: {
      about: [report('R1', emote('E1', 'pupHmm', 'REJECTED')), report('R2', null), report('R3', emote('E3', 'dogHmm', 'TAKEN_DOWN')), report('R4', emote('E4', 'catHmm', 'APPROVED'), 'DISMISSED')],
      by: [],
    },
  });
  render(AccountReports, { accountId: 'A1' });
  const row = async (name: string) => (await screen.findByText(name, { exact: false })).closest('li')!;
  expect(within(await row('pupHmm')).getByText('Rejected')).toBeTruthy();
  expect(within(await row('Deleted emote')).getByText('Removed')).toBeTruthy();
  expect(within(await row('dogHmm')).getByText('Taken down')).toBeTruthy();
  expect(within(await row('catHmm')).getByText('Dismissed')).toBeTruthy();
});

it('says what became of the emote, whose report keeps it when it is deleted', async () => {
  const at = '2026-12-20T11:00:00Z';
  gql.mockResolvedValue({
    accountReports: {
      about: [report('R1', emote('E1', 'pupHmm', 'PENDING', { at })), report('R2', emote('E2', 'dogHmm', 'TAKEN_DOWN', { at })), report('R3', emote('E3', 'catHmm', 'APPROVED'))],
      by: [],
    },
  });
  render(AccountReports, { accountId: 'A1' });
  const row = async (name: string) => (await screen.findByText(name)).closest('li')!;
  expect(within(await row('pupHmm')).getByText('Deleted')).toBeTruthy();
  // A takedown takes deleted ones along: that is what happened to it.
  expect(within(await row('dogHmm')).getByText('Taken down')).toBeTruthy();
  // Restored since: neither word fits any more.
  expect(within(await row('catHmm')).getByText('Resolved')).toBeTruthy();
});
