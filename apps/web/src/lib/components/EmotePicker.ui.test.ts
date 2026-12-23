import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), fetchWith: (signal: AbortSignal) => ({ signal }) }));

import EmotePicker, { type PickedEmote } from './EmotePicker.svelte';

const emote = (id: string, name: string, owner = 'quietoak'): PickedEmote => ({
  id,
  name,
  state: 'APPROVED' as PickedEmote['state'],
  processing: 'READY' as PickedEmote['processing'],
  animated: false,
  tags: [],
  host: `https://cdn.example.test/${id}`,
  createdAt: '2026-11-01T12:00:00.000Z',
  channelCount: 0,
  visibility: 'PUBLIC' as PickedEmote['visibility'],
  approvals: { publicListing: 'APPROVED', personalUse: 'APPROVED', listingRequested: true } as PickedEmote['approvals'],
  flags: { zeroWidth: false, private: false, wide: false },
  owner: { id: `o-${owner}`, displayName: owner, avatar: null },
  deleted: null,
  files: [{ name: '1x.webp', format: 'WEBP' as PickedEmote['files'][number]['format'], scale: 1, width: 32, height: 32, size: 900, isStatic: false }],
});
const found = [emote('e1', 'catJAM'), emote('e2', 'catDance', 'pixelmoth'), emote('e3', 'catSit')];

beforeEach(() => {
  gql.mockReset().mockResolvedValue({ quickSearch: { emotes: found, users: [] } });
});
afterEach(() => cleanup());

async function typed(text: string, props: Record<string, unknown> = {}) {
  const user = userEvent.setup();
  const r = render(EmotePicker, { props: { value: null, ...props } });
  const box = screen.getByRole('combobox');
  await user.type(box, text);
  await screen.findAllByRole('option');
  return { user, box, r };
}

describe('a pasted ID or link', () => {
  it.each(['7283719283719283', 'https://cyex.tv/emotes/7283719283719283?tab=activity', 'https://cyex.tv/me/emotes/7283719283719283'])('%s shows that emote', async (text) => {
    gql.mockImplementation(async (_doc: unknown, v: { id?: string }) => (v.id ? { emote: v.id === '7283719283719283' ? emote('e9', 'peepoHappy') : null } : { quickSearch: { emotes: [], users: [] } }));
    await typed(text);
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual([expect.stringContaining('peepoHappy')]);
  });
  it('a link to nothing says so and searches no names', async () => {
    gql.mockResolvedValue({ emote: null });
    const user = userEvent.setup();
    render(EmotePicker, { props: { value: null } });
    await user.type(screen.getByRole('combobox'), 'https://cyex.tv/emotes/7283719283719283');
    expect(await screen.findByText('No emote found with that link.')).toBeTruthy();
    expect(gql.mock.calls.every((c) => 'id' in c[1])).toBe(true);
  });
});

describe('the emote picker', () => {
  it('is a labelled combobox that lists the search results with their pictures and owners', async () => {
    await typed('cat', { label: 'Version' });
    const box = screen.getByRole('combobox', { name: 'Version' });
    expect(box.getAttribute('aria-autocomplete')).toBe('list');
    expect(box.getAttribute('aria-expanded')).toBe('true');
    expect(box.getAttribute('aria-controls')).toBe(screen.getByRole('listbox').id);
    const rows = screen.getAllByRole('option');
    expect(rows).toHaveLength(3);
    expect(rows[0].textContent).toContain('catJAM');
    expect(rows[1].textContent).toContain('by pixelmoth');
    expect(rows[0].querySelector('img')).toBeTruthy();
    expect(gql.mock.calls[0][1]).toEqual({ query: 'cat' });
  });

  it('moves the active row with the arrows (wrapping) and Enter picks it', async () => {
    const { user, box } = await typed('cat');
    expect(box.getAttribute('aria-activedescendant')).toBeNull();
    await user.keyboard('{ArrowDown}');
    expect(document.getElementById(box.getAttribute('aria-activedescendant')!)?.textContent).toContain('catJAM');
    await user.keyboard('{ArrowDown}{ArrowDown}{ArrowDown}');
    expect(document.getElementById(box.getAttribute('aria-activedescendant')!)?.textContent).toContain('catJAM');
    await user.keyboard('{ArrowUp}');
    expect(document.getElementById(box.getAttribute('aria-activedescendant')!)?.textContent).toContain('catSit');
    await user.keyboard('{Enter}');
    expect(screen.getByRole('group').textContent).toContain('catSit');
    expect(screen.getByRole('button', { name: 'Change' })).toBeTruthy();
    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('picks the only row with Enter, and does nothing with several and none active', async () => {
    const { user } = await typed('cat');
    await user.keyboard('{Enter}');
    expect(screen.queryByRole('group')).toBeNull();
    cleanup();
    gql.mockResolvedValue({ quickSearch: { emotes: [found[0]], users: [] } });
    await typed('catj');
    await userEvent.keyboard('{Enter}');
    expect(screen.getByRole('group').textContent).toContain('catJAM');
  });

  it('leaves out the emotes it was told to', async () => {
    await typed('cat', { exclude: ['e2'] });
    expect(screen.getAllByRole('option').map((r) => r.textContent)).toHaveLength(2);
    expect(screen.queryByText('catDance')).toBeNull();
  });

  it('picks with a click, and Change goes back to the field', async () => {
    const { user } = await typed('cat');
    await user.click(screen.getAllByRole('option')[1]);
    expect(screen.getByRole('group').textContent).toContain('catDance');
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Change' })));
    await user.click(screen.getByRole('button', { name: 'Change' }));
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('combobox')));
  });

  it('Escape closes the list and nothing else; the next one is the caller’s', async () => {
    const onescape = vi.fn();
    const { user } = await typed('cat', { onescape });
    const outer = vi.fn();
    document.addEventListener('keydown', outer);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(onescape).not.toHaveBeenCalled();
    expect(outer).not.toHaveBeenCalled();
    await user.keyboard('{Escape}');
    document.removeEventListener('keydown', outer);
    expect(onescape).toHaveBeenCalledTimes(1);
  });

  it('says so when nothing is found, and when search is down', async () => {
    gql.mockResolvedValue({ quickSearch: { emotes: [], users: [] } });
    const user = userEvent.setup();
    render(EmotePicker, { props: { value: null } });
    await user.type(screen.getByRole('combobox'), 'zzzz');
    expect(await screen.findByText(/No emote found for/)).toBeTruthy();
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    cleanup();
    gql.mockRejectedValue(new Error('down'));
    render(EmotePicker, { props: { value: null } });
    await user.type(screen.getByRole('combobox'), 'cat');
    expect(await screen.findByText(/Search isn’t available right now/)).toBeTruthy();
  });

  it('shows a given emote and an error', () => {
    render(EmotePicker, { props: { value: found[0], error: 'Pick the original.' } });
    expect(screen.getByRole('group').textContent).toContain('catJAM');
    expect(screen.getByRole('alert').textContent).toBe('Pick the original.');
  });

  it('asks nothing until something is typed', async () => {
    const user = userEvent.setup();
    render(EmotePicker, { props: { value: null } });
    await user.click(screen.getByRole('combobox'));
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(gql).not.toHaveBeenCalled();
  });
});
