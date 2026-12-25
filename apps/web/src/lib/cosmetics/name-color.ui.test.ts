// A name without a paint is drawn in the account's role colour, readable in each theme, or in
// the text colour for a plain user (never the colour of what surrounds it).
import { render } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { contrast, FLOOR_RATIO, GROUND } from './paint';
import { nameInk } from './name-color';
import { forgetLooks, freshLook, looks, picked, seedLook } from './store.svelte';
import PaintedName from './PaintedName.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const SUNSET = { id: 'P1', name: 'Sunset', kind: 'LINEAR_GRADIENT', angle: 90, repeat: false, shape: 'CIRCLE', color: '#FF7A45',
  stops: [{ at: 0, color: '#FF7A45' }, { at: 1, color: '#8F5BFF' }], shadows: [], image: null } as never;

beforeEach(() => {
  forgetLooks();
  gql.mockReset();
  gql.mockResolvedValue({ accountCosmetics: [] });
});

describe('nameInk', () => {
  it('keeps a mid-tone as it is in both themes', () => {
    expect(nameInk('#3b82f6')).toEqual({ dark: '#3b82f6', light: '#3b82f6' });
  });

  it('lightens a dark colour for the dark theme and darkens a pale one for the light theme', () => {
    const navy = nameInk('#101850')!;
    expect(navy.light).toBe('#101850');
    expect(contrast(navy.dark, GROUND.dark)).toBeGreaterThanOrEqual(FLOOR_RATIO);
    const pale = nameInk('#fff3a0')!;
    expect(pale.dark).toBe('#fff3a0');
    expect(contrast(pale.light, GROUND.light)).toBeGreaterThanOrEqual(FLOOR_RATIO);
  });

  it('is nothing for no colour or a broken one', () => {
    expect(nameInk(null)).toBeNull();
    expect(nameInk(undefined)).toBeNull();
    expect(nameInk('red')).toBeNull();
  });
});

describe('PaintedName without a paint', () => {
  it('draws a plain user in the text colour', () => {
    const { container } = render(PaintedName, { name: 'quietoak' });
    const txt = container.querySelector<HTMLElement>('.txt')!;
    expect(txt.classList.contains('plain')).toBe(true);
    expect(txt.classList.contains('role')).toBe(false);
  });

  it('draws a role colour as given, per theme', () => {
    const { container } = render(PaintedName, { name: 'quietoak', color: '#3b82f6' });
    const txt = container.querySelector<HTMLElement>('.txt')!;
    expect(txt.classList.contains('role')).toBe(true);
    expect(txt.style.getPropertyValue('--nc-d')).toBe('#3b82f6');
    expect(txt.style.getPropertyValue('--nc-l')).toBe('#3b82f6');
  });

  it('lets a paint win over the role colour', () => {
    const { container } = render(PaintedName, { name: 'quietoak', color: '#3b82f6', paint: SUNSET });
    const txt = container.querySelector<HTMLElement>('.txt')!;
    expect(txt.classList.contains('role')).toBe(false);
    expect(txt.getAttribute('style')).toContain('linear-gradient');
  });

  it('finds its look by account id, the role colour included when the API sends one', () => {
    seedLook('A1', { badge: null, paint: null, nameColor: '#2f9e5b' });
    const { container } = render(PaintedName, { name: 'pixelmoth', accountId: 'A1' });
    expect(container.querySelector<HTMLElement>('.txt')!.style.getPropertyValue('--nc-d')).toBe('#2f9e5b');
  });

  it('asks the API for the role colour by account id, with plain users listed too', async () => {
    gql.mockResolvedValue({ accountCosmetics: [{ accountId: 'A2', badge: null, paint: null, nameColor: '#e0484e' }] });
    const { container } = render(PaintedName, { name: 'redfern', accountId: 'A2' });
    await vi.waitFor(() => expect(container.querySelector<HTMLElement>('.txt')!.classList.contains('role')).toBe(true));
    const [doc, vars] = gql.mock.calls[0];
    expect(String(doc)).toMatch(/withNameColor:\s*true/);
    expect(String(doc)).toContain('nameColor');
    expect(vars).toEqual({ accountIds: ['A2'] });
  });

  it('keeps the role colour when the account picks a paint or the catalog refreshes', () => {
    seedLook('A3', { badge: null, paint: null, nameColor: '#2f9e5b' });
    expect(freshLook(looks.A3, { badges: new Map(), paints: new Map(), fonts: [] }).nameColor).toBe('#2f9e5b');
    const owned = { badges: [], paints: [SUNSET], badgeId: null, paintId: null } as never;
    picked('A3', owned, { paintId: 'P1' });
    expect(looks.A3).toMatchObject({ paint: SUNSET, nameColor: '#2f9e5b' });
  });
});
