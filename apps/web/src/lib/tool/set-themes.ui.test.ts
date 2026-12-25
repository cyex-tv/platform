import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import SetThemes from './SetThemes.svelte';
import { lookLine, options, themeDate } from './set-themes';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const name = (q: unknown) => String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
const emote = (id: string) => ({ id, name: id, state: 'PENDING', flags: {}, files: [], owner: null }) as never;
const season = { id: 's', key: 'christmas', name: 'Christmas', defaultStart: '12-01', defaultEnd: '12-26', moving: false, retired: false, years: [] };
const xmas = { id: 't1', name: 'Christmas', season, automatic: false, timeZone: 'UTC', versions: 1, runningUntil: '2026-12-26' };
const off = { setId: 'set', themes: [xmas], activeId: null, endsWithSeason: false };
const slot = { name: 'wave', emote: emote('normal'), version: emote('snowy'), suggestions: [emote('snowy')] };

beforeEach(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => gql.mockReset());

function mount(answers: Record<string, unknown>) {
  gql.mockImplementation(async (q: unknown) => answers[name(q)!]);
  const onchange = vi.fn(async () => {});
  render(SetThemes, { setId: 'set', names: ['wave', 'hello'], onchange });
  return onchange;
}
const sent = (op: string) => gql.mock.calls.find(([q]) => name(q) === op)?.[1];

describe('the Themes tab', () => {
  it('shows a theme until its season ends and tells the page', async () => {
    const onchange = mount({ SetThemes: { setThemes: off }, SetThemeSlots: { setThemeSlots: [slot] }, SwitchSetTheme: { switchSetTheme: { ...off, activeId: 't1', endsWithSeason: true } } });
    await fireEvent.click(await screen.findByRole('button', { name: /Christmas/ }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Show this theme' }));
    expect(sent('SwitchSetTheme')).toEqual({ setId: 'set', themeId: 't1', untilSeasonEnds: true });
    expect(await screen.findByText(/On until 2026\/12\/26/)).toBeTruthy();
    expect(onchange).toHaveBeenCalledTimes(1);
  });

  it('keeps the season end in place while the theme is on, and saves it', async () => {
    const running = { ...off, activeId: 't1', endsWithSeason: true };
    const onchange = mount({ SetThemes: { setThemes: running }, SetThemeSlots: { setThemeSlots: [slot] }, SwitchSetTheme: { switchSetTheme: { ...running, endsWithSeason: false } } });
    const box = (await screen.findByRole('checkbox', { name: /Switch back when the season ends/ })) as HTMLInputElement;
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    expect(sent('SwitchSetTheme')).toEqual({ setId: 'set', themeId: 't1', untilSeasonEnds: false });
    expect(await screen.findByText('On until you switch back.')).toBeTruthy();
    expect(box.checked).toBe(false);
    expect(onchange).not.toHaveBeenCalled();
  });

  it('goes back to the normal emote of one row', async () => {
    const onchange = mount({ SetThemes: { setThemes: off }, SetThemeSlots: { setThemeSlots: [slot] }, PickSetThemeVersion: { pickSetThemeVersion: off } });
    await fireEvent.click(await screen.findByRole('button', { name: /Christmas/ }));
    const row = within(await screen.findByRole('group', { name: 'Emote for wave' }));
    expect(row.getByRole('button', { name: 'snowy' }).getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(row.getByRole('button', { name: 'Normal emote' }));
    expect(sent('PickSetThemeVersion')).toEqual({ themeId: 't1', name: 'wave', emoteId: null });
    await vi.waitFor(() => expect(row.getByRole('button', { name: 'Normal emote' }).getAttribute('aria-pressed')).toBe('true'));
    // The theme is off: the set's emotes did not change.
    expect(onchange).not.toHaveBeenCalled();
  });
});

describe('its words and choices', () => {
  it('writes dates and lines as the site does', () => {
    expect(themeDate('2026-12-26')).toBe('2026/12/26');
    expect(lookLine(null)).toBe('The set as you built it');
    expect(lookLine(xmas)).toBe('1 emote changed');
    expect(lookLine({ ...xmas, versions: 3, automatic: true })).toBe('3 emotes changed · automatic');
  });
  it('offers a hand-picked emote beside the approved ones, once', () => {
    const ids = (s: typeof slot) => options(s).map((o) => (o.emote as { id: string }).id);
    expect(ids(slot)).toEqual(['normal', 'snowy']);
    expect(ids({ ...slot, version: emote('mine') })).toEqual(['normal', 'snowy', 'mine']);
  });
});
