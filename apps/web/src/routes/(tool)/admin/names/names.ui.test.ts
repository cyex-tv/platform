import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, denied } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/names') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => !denied.has(p) }));

type Script = { id: string; name: string; sample: string; enabled: boolean };
let live: { scripts: Script[]; symbols: string; updatedAt: string | null; updatedBy: { id: string; displayName: string; avatar: string | null } | null };

beforeEach(() => {
  denied.clear();
  live = {
    scripts: [
      { id: 'latin', name: 'Latin', sample: 'Aa Ñ ß', enabled: true },
      { id: 'arabic', name: 'Arabic', sample: 'ا ب ج', enabled: false },
      { id: 'other', name: 'Other scripts', sample: 'ᏣᎳᎩ ᐃᓄ', enabled: true },
    ],
    symbols: "_-.:;!?'()<>=+*&#^~",
    updatedAt: '2026-12-10T10:00:00.000Z',
    updatedBy: { id: '1', displayName: 'nora_byte', avatar: null },
  };
  gql.mockReset().mockImplementation(async (q: unknown, vars?: { blocked?: string[] }) => {
    const op = String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
    if (op === 'NameRules') return { nameRules: live };
    if (op === 'SetNameScripts') {
      live = { ...live, scripts: live.scripts.map((s) => ({ ...s, enabled: !vars!.blocked!.includes(s.id) })), updatedAt: '2026-12-12T10:00:00.000Z' };
      return { setNameScripts: live };
    }
    throw new Error(`unexpected ${op}`);
  });
});

const sw = (id: string) => document.getElementById(`nm-${id}`) as HTMLInputElement;
const save = () => screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;

describe('name rules page', () => {
  it('lists every script with its sample and switch, and who changed them last', async () => {
    render(Page);
    await vi.waitFor(() => expect(sw('latin')).toBeTruthy());
    expect(sw('latin').checked).toBe(true);
    expect(sw('arabic').checked).toBe(false);
    expect(document.body.textContent).toContain('ا ب ج');
    expect(document.body.textContent).toContain('Last changed 2026/12/10 by nora_byte.');
    expect(document.body.textContent).toContain('_ - . : ; ! ? \' ( ) < > = + * & # ^ ~');
    expect(save().disabled).toBe(true);
  });

  it('saves the switched-off scripts and shows the answer', async () => {
    render(Page);
    await vi.waitFor(() => expect(sw('latin')).toBeTruthy());
    await fireEvent.click(sw('arabic'));
    await fireEvent.click(sw('other'));
    expect(save().disabled).toBe(false);
    await fireEvent.click(save());
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => String(c[0]).includes('SetNameScripts'))).toBe(true));
    const call = gql.mock.calls.find((c) => String(c[0]).includes('SetNameScripts'))!;
    expect(call[1]).toEqual({ blocked: ['other'] });
    await vi.waitFor(() => expect(document.body.textContent).toContain('Last changed 2026/12/12'));
    expect(save().disabled).toBe(true);
  });

  it('refuses to switch every script off', async () => {
    render(Page);
    await vi.waitFor(() => expect(sw('latin')).toBeTruthy());
    await fireEvent.click(sw('latin'));
    await fireEvent.click(sw('other'));
    expect(await screen.findByText('At least one script has to stay on.')).toBeTruthy();
    await fireEvent.click(save());
    expect(gql.mock.calls.some((c) => String(c[0]).includes('SetNameScripts'))).toBe(false);
  });

  it('reads the same without the permission, switches off', async () => {
    denied.add('names.settings');
    render(Page);
    await vi.waitFor(() => expect(sw('latin')).toBeTruthy());
    expect(sw('latin').disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(document.body.textContent).toContain('Requires the “Tune name rules” permission to change.');
  });
});
