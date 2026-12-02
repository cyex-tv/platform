// The profile's set picker (ADR 0048): sets grouped by account, groups that open and close, and
// Activate puts the set on the channel.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import SwapSetDialog from './SwapSetDialog.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const op = (doc: unknown) => /(query|mutation) (\w+)/.exec(String(doc))?.[2] ?? '';
const set = (id: string, name: string) => ({ id, name, visibility: 'LISTED', capacity: 1000, slotsUsed: 3 });
const updates: unknown[] = [];

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
  updates.length = 0;
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, v: Record<string, unknown>) => {
    switch (op(doc)) {
      case 'Channel':
        return { channelByLogin: { platform: 'TWITCH', platformChannelId: 'C1', login: 'owner', activeSetId: 'S1', allowPersonalEmotes: true, account: { id: 'O', displayName: 'owner', avatar: null } } };
      case 'ChannelActivatableSets':
        return {
          channelActivatableSets: [
            { account: { id: 'O', displayName: 'owner', avatar: null }, sets: [set('S1', 'Main'), set('S2', 'Subathon')] },
            { account: { id: 'B', displayName: 'buddy', avatar: null }, sets: [set('S3', 'Buddy main')] },
          ],
        };
      case 'UpdateChannel':
        updates.push(v);
        return { updateChannelSettings: { activeSetId: (v.input as { activeSetId: string }).activeSetId, allowPersonalEmotes: true } };
    }
    throw new Error(`not in this test: ${op(doc)}`);
  });
});

describe('the set picker', () => {
  it('groups the sets by account, marks the active one and activates another account’s set', async () => {
    const onchanged = vi.fn();
    const { component } = render(SwapSetDialog, { name: 'owner', channels: [{ platform: 'TWITCH', login: 'owner', set: { id: 'S1', name: 'Main' } }], onchanged });
    component.open();
    const buddy = await screen.findByRole('button', { name: /buddy/ });
    expect(screen.getByRole('button', { name: /owner/ }).getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText('Active')).toBeTruthy();
    // A group closes and opens again.
    await fireEvent.click(buddy);
    expect(screen.queryByText('Buddy main')).toBeNull();
    await fireEvent.click(buddy);
    const row = screen.getByText('Buddy main').closest('li')!;
    await fireEvent.click(within(row).getByRole('button', { name: 'Activate' }));
    await waitFor(() => expect(onchanged).toHaveBeenCalled());
    expect(updates).toEqual([{ platform: 'TWITCH', id: 'C1', input: { activeSetId: 'S3' } }]);
  });
});
