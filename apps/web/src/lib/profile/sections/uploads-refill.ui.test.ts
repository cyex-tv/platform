// Your uploads (2026/11/30): deleting an emote pulls the next page's first emote up, so the page
// stays full.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { forgetMe, session } from '$lib/tool/session.svelte';
import MyUploads from './MyUploads.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/U1/uploads'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn() }));

const OWNER = { id: 'OWN', displayName: 'quietoak' };
const emote = (n: number) => ({
  id: `E${n}`, name: `e${n}`, host: `https://cdn.example/E${n}`, animated: false, owner: OWNER, state: 'APPROVED',
  files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }], flags: null, createdAt: '',
});

let all: ReturnType<typeof emote>[] = [];
beforeEach(() => {
  all = Array.from({ length: 52 }, (_, i) => emote(i + 1));
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, vars: { page?: number; perPage?: number; id?: string }) => {
    const d = String(doc);
    if (d.includes('ImportSources')) return { importSources: [] };
    if (d.includes('MyEmotes')) {
      const from = ((vars.page ?? 1) - 1) * (vars.perPage ?? 50);
      return { myEmotes: { items: all.slice(from, from + (vars.perPage ?? 50)), total: all.length } };
    }
    if (d.includes('DeleteEmote')) {
      all = all.filter((e) => e.id !== vars.id);
      return { deleteEmote: true };
    }
    if (d.includes('EditorOf')) return { editorOf: [] };
    if (d.includes('MySets')) return { mySets: [], editorSets: [], editorOf: [], myChannels: [] };
    return {};
  });
  forgetMe();
  session.known = true;
  session.me = { id: 'OWN', createdAt: '', permissions: [], identities: [] } as unknown as typeof session.me;
});
afterEach(() => {
  cleanup();
  forgetMe();
});

// No layout in the test: the grid counts as 8 columns, so a page is 5 rows of 8.
it('a delete pulls the next page’s first emote up', async () => {
  const user = userEvent.setup();
  render(MyUploads, {});
  const grid = await screen.findByRole('list', { name: 'Your emotes' });
  await waitFor(() => expect(within(grid).getAllByRole('listitem')).toHaveLength(40));
  expect(grid.textContent).not.toContain('e41');

  const tile = grid.querySelector('li[data-id="E1"] .tile')!;
  await user.pointer({ keys: '[MouseRight]', target: tile });
  await user.click(screen.getByRole('menuitem', { name: 'Delete emote' }));
  await user.click(await screen.findByRole('button', { name: 'Delete' }));

  await waitFor(() => expect(grid.querySelector('li[data-id="E41"]')).not.toBeNull(), { timeout: 2000 });
  expect(within(grid).getAllByRole('listitem')).toHaveLength(40);
  expect(grid.querySelector('li[data-id="E1"]')).toBeNull();
});

// A page is five whole rows of the columns the grid makes (2026/12/05): a narrower window asks
// for the same page again at its smaller size.
it('asks again at five rows of the new columns when the width changes', async () => {
  const { columnsFor, tileSpec, uploadColumns } = await import('$lib/components/browse/params');
  let width = 0;
  const spy = vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => width);
  const fire: (() => void)[] = [];
  const Real = globalThis.ResizeObserver;
  globalThis.ResizeObserver = class {
    constructor(cb: () => void) {
      fire.push(cb);
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
  try {
    const { min, gap } = tileSpec(window.innerWidth);
    const sizes = () => gql.mock.calls.filter(([d]) => String(d).includes('MyEmotes')).map(([, v]) => v.perPage);
    width = 6 * (min + gap);
    render(MyUploads, {});
    const grid = await screen.findByRole('list', { name: 'Your emotes' });
    const wide = columnsFor(width, min, gap);
    await waitFor(() => expect(within(grid).getAllByRole('listitem')).toHaveLength(wide * 5));
    expect(sizes()).toEqual([wide * 5]);

    width = 3 * (min + gap);
    fire.forEach((f) => f());
    const narrow = columnsFor(width, min, gap);
    expect(narrow).toBeLessThan(wide);
    await waitFor(() => expect(within(grid).getAllByRole('listitem')).toHaveLength(narrow * 5));
    expect(sizes()).toEqual([wide * 5, narrow * 5]);
  } finally {
    spy.mockRestore();
    globalThis.ResizeObserver = Real;
    uploadColumns.set(null);
  }
});

it('opens the emote’s own page, not its editor', async () => {
  render(MyUploads, {});
  const grid = await screen.findByRole('list', { name: 'Your emotes' });
  await waitFor(() => expect(grid.querySelector('li[data-id="E1"] a.tile')?.getAttribute('href')).toBe('/emotes/E1'));
});

// The header has Upload from 720px on (2027/01/01), so your own page shows its own only on phones.
// On an account you manage it always shows, because it uploads for them, and only when you may.
it('leaves Upload to the header on your own uploads, except on phones', async () => {
  render(MyUploads, {});
  await screen.findByRole('list', { name: 'Your emotes' });
  expect(screen.getByRole('button', { name: 'Import from other platforms' })).not.toBeNull();
  expect(document.querySelector('a[href="/me/upload"]')?.classList.contains('phone')).toBe(true);
});

it('keeps Upload for an account you manage, only when you may upload for it', async () => {
  const shown = render(MyUploads, { accountId: 'A&B', name: 'lumen_fox' });
  expect(screen.getByRole('link', { name: 'Upload' }).getAttribute('href')).toBe('/me/upload?for=A%26B');
  expect(screen.getByRole('link', { name: 'Upload' }).classList.contains('phone')).toBe(false);
  expect(screen.queryByRole('button', { name: 'Import from other platforms' })).toBeNull();
  shown.unmount();
  render(MyUploads, { accountId: 'A&B', name: 'lumen_fox', canUpload: false });
  expect(screen.queryByRole('link', { name: 'Upload' })).toBeNull();
});
