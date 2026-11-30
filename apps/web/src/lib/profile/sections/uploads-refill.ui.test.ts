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
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/U1?s=uploads'), state: {} } }));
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

it('a delete pulls the next page’s first emote up', async () => {
  const user = userEvent.setup();
  render(MyUploads, {});
  const grid = await screen.findByRole('list', { name: 'Your emotes' });
  await waitFor(() => expect(within(grid).getAllByRole('listitem')).toHaveLength(50));
  expect(grid.textContent).not.toContain('e51');

  const tile = grid.querySelector('li[data-id="E1"] .tile')!;
  await user.pointer({ keys: '[MouseRight]', target: tile });
  await user.click(screen.getByRole('menuitem', { name: 'Delete emote' }));
  await user.click(await screen.findByRole('button', { name: 'Delete' }));

  await waitFor(() => expect(grid.querySelector('li[data-id="E51"]')).not.toBeNull(), { timeout: 2000 });
  expect(within(grid).getAllByRole('listitem')).toHaveLength(50);
  expect(grid.querySelector('li[data-id="E1"]')).toBeNull();
});
