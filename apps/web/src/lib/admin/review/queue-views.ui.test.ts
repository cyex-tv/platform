// The list and grid views: inline verdicts on each upload, selection, and opening one.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import { forgetLooks } from '$lib/cosmetics/store.svelte';
import QueueList from './QueueList.svelte';
import QueueGrid from './QueueGrid.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const file = (scale: number, w = 32) => ({ name: `${scale}x.webp`, format: 'WEBP', isStatic: false, scale, width: w * scale, height: 32 * scale, size: 1000 });
const emote = (id: string, name: string, w = 32) =>
  ({
    id, name, state: 'PENDING', processing: 'DONE', visibility: 'PUBLIC', animated: false, tags: [], createdAt: '2026-11-21T10:00:00Z', host: 'https://cdn.example/e',
    flags: { zeroWidth: false, wide: false, private: false }, owner: { id: 'OWN', displayName: 'byteNod' }, approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: false },
    files: [1, 2, 3, 4].map((k) => file(k, w)),
  }) as unknown as EmoteFieldsFragment;

const both = { listing: true, personal: true };
const props = () => ({
  items: [emote('E1', 'pupHmm'), emote('E2', 'longBoi', 128)], cur: 'E1', inspected: null, picked: new Set<string>(), subscribers: new Set<string>(), busy: null,
  mode: 'main' as const, reviewer: both, onfocus: vi.fn(), onopen: vi.fn(), onpick: vi.fn(), onact: vi.fn(),
});

beforeEach(() => {
  forgetLooks();
  gql.mockReset();
  gql.mockResolvedValue({ accountCosmetics: [] });
});

describe('the list view', () => {
  it('approves and denies inline, one row each', async () => {
    const p = props();
    render(QueueList, p);
    await fireEvent.click(screen.getByRole('button', { name: 'Approve pupHmm' }));
    expect(p.onact).toHaveBeenLastCalledWith(p.items[0], 'listing');
    await fireEvent.click(screen.getByRole('button', { name: 'Deny listing longBoi' }));
    expect(p.onact).toHaveBeenLastCalledWith(p.items[1], 'deny-listing');
    expect(p.onopen).not.toHaveBeenCalled();
  });

  it('says on the quieter Approve both when personal use will be denied', () => {
    render(QueueList, props());
    const buttons = screen.getAllByRole('button', { name: /^Approve both/ });
    expect(buttons[0].getAttribute('aria-label')).toBe('Approve both');
    expect(buttons[1].getAttribute('aria-label')).toBe('Approve both (Personal use will be denied: too wide)');
  });

  it('opens a row on click and selects with its tick', async () => {
    const p = props();
    const { container } = render(QueueList, p);
    await fireEvent.click(container.querySelector('[data-card="E2"] .nm')!);
    expect(p.onopen).toHaveBeenCalledWith('E2');
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Select pupHmm' }));
    expect(p.onpick).toHaveBeenCalledWith('E1', false);
  });
});

describe('an animation', () => {
  it('says beside its quick Approve how many frames it has, in both views', () => {
    const p = { ...props(), items: [{ ...emote('E1', 'pupHmm'), animated: true, frameCount: 1200 }, emote('E2', 'longBoi')] };
    const flags = (page: { container: HTMLElement }, id: string) => page.container.querySelector(`[data-card="${id}"] .fl`)!.textContent!;
    const list = render(QueueList, p);
    expect(flags(list, 'E1')).toContain('1.200 frames');
    expect(flags(list, 'E2')).not.toContain('frame');
    list.unmount();
    const grid = render(QueueGrid, p);
    expect(flags(grid, 'E1')).toContain('1.200 frames');
    expect(flags(grid, 'E2')).not.toContain('frame');
  });
});

describe('the grid view', () => {
  it('has quick verdicts on each card', async () => {
    const p = props();
    render(QueueGrid, p);
    await fireEvent.click(screen.getByRole('button', { name: 'Approve pupHmm' }));
    expect(p.onact).toHaveBeenLastCalledWith(p.items[0], 'listing');
    await fireEvent.click(screen.getAllByRole('button', { name: /^Approve both/ })[0]);
    expect(p.onact).toHaveBeenLastCalledWith(p.items[0], 'both');
    expect(p.onopen).not.toHaveBeenCalled();
  });
});
