// Deleted emotes are for staff with emotes.view_deleted only: the browse filters offer "Include
// deleted" to them alone (off by default), and a deleted emote's tile carries a bin flag that
// stacks with the others.
import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { session } from '$lib/tool/session.svelte';
import EmoteTile, { tileFlags } from '$lib/components/EmoteTile.svelte';
import BrowseFilters from './BrowseFilters.svelte';
import { parse } from './params';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const as = (permissions: string[]) => {
  session.me = { id: 'A1', permissions, identities: [] } as unknown as typeof session.me;
};
afterEach(() => {
  cleanup();
  session.me = null;
});

describe('Include deleted', () => {
  it('is not offered without the permission', () => {
    as(['emotes.review']);
    render(BrowseFilters, { view: parse(new URLSearchParams('')), onchange: () => {} });
    expect(screen.queryByText('Include deleted')).toBeNull();
  });

  it('is offered, off, to holders, and turns the filter on', async () => {
    as(['emotes.view_deleted']);
    const onchange = vi.fn();
    render(BrowseFilters, { view: parse(new URLSearchParams('')), onchange });
    const box = screen.getByRole('checkbox', { name: /Include deleted/ }) as HTMLInputElement;
    expect(box.checked).toBe(false);
    await userEvent.setup().click(box);
    expect(onchange).toHaveBeenCalledWith({ deleted: true });
  });
});

describe('the Deleted tile flag', () => {
  const base = { id: 'E1', name: 'oldPog', host: 'https://cdn.example/e/1', animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }] };

  it('comes first and stacks with the other flags', () => {
    const flags = tileFlags({ ...base, flags: { zeroWidth: true }, visibility: 'UNLISTED', approvals: { personalUse: 'DENIED' }, deleted: { at: '2026-11-25T08:30:00Z' } });
    expect(flags.map((f) => f.key)).toEqual(['deleted', 'zero-width', 'unlisted', 'no-personal']);
    expect(flags[0]).toMatchObject({ label: 'Deleted', icon: 'trash' });
  });

  it('is only there when the emote is deleted', () => {
    expect(tileFlags({ ...base, deleted: null }).map((f) => f.key)).toEqual([]);
    const { container } = render(EmoteTile, { emote: { ...base, deleted: { at: '2026-11-25T08:30:00Z' } } });
    expect(container.querySelector('.flag.deleted')).toBeTruthy();
    expect(container.textContent).toMatch(/deleted/);
  });
});
