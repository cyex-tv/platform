// The badges page by permission: Edit needs cosmetics.manage, Delete needs cosmetics.delete (which
// the broad permission includes).
import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, only } = vi.hoisted(() => ({ gql: vi.fn(), only: { has: new Set<string>() } }));
const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }, { name: '4x.webp', width: 72, height: 72, isStatic: false }] };
const BADGE = { id: 'B1', name: 'Frost', tooltip: 'Cold', requiresSubscription: false, image: IMAGE };
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/cosmetics/badges?badge=B1') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => only.has.has(p) }));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadCatalog: async () => ({ badges: new Map([['B1', BADGE]]), paints: new Map() }),
  forgetCatalog: () => {},
}));

beforeEach(() => {
  gql.mockReset().mockResolvedValue({});
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('badges by permission', () => {
  it('cosmetics.delete opens the page and deletes, but cannot edit or create', async () => {
    only.has = new Set(['cosmetics.delete']);
    render(Page);
    expect(await screen.findByRole('button', { name: 'Delete' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: /New badge/ })).toBeNull();
  });

  it('cosmetics.manage edits and deletes', async () => {
    only.has = new Set(['cosmetics.manage']);
    render(Page);
    expect(await screen.findByRole('button', { name: 'Edit' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeTruthy();
  });
});
