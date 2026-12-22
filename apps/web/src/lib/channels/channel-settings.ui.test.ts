// A channel's settings in the Channel settings pop-up (moved from the old /me/channels page tests).
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import ChannelSettings from './ChannelSettings.svelte';
import type { Eligible } from './panels';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const entry = (permissions: string[] | null = null): Eligible => ({
  channel: { platform: 'TWITCH', platformChannelId: 'c1', login: 'ana', activeSetId: null, separateSets: true, allowPersonalEmotes: false, modifiers: 'ALL', account: { id: 'A', displayName: 'Ana' } } as Eligible['channel'],
  owner: permissions ? 'Ana' : null,
  permissions,
  sets: [{ id: 's1', name: 'Main' }],
});
const isUpdate = (vars: unknown) => !!vars && typeof vars === 'object' && 'input' in vars;

afterEach(() => gql.mockReset());

describe('channel controls while a save is on its way', () => {
  it('stay focusable (aria-disabled, not disabled) so keyboard focus survives the save', async () => {
    let finish!: (v: unknown) => void;
    gql.mockImplementation((_q: unknown, vars: unknown) => (isUpdate(vars) ? new Promise((r) => (finish = r)) : Promise.resolve({ channelWebhooks: [] })));
    render(ChannelSettings, { entry: entry() });
    const sw = screen.getByRole('checkbox', { name: 'Personal emotes' }) as HTMLInputElement;
    sw.focus();
    await fireEvent.click(sw);
    await vi.waitFor(() => expect(sw.getAttribute('aria-disabled')).toBe('true'));
    expect(sw.disabled).toBe(false);
    expect(document.activeElement).toBe(sw);
    finish({ updateChannelSettings: { activeSetId: null, allowPersonalEmotes: true, modifiers: 'ALL' } });
    await vi.waitFor(() => expect(sw.getAttribute('aria-disabled')).toBe('false'));
    expect(document.activeElement).toBe(sw);
  });
});

describe('emote modifiers setting', () => {
  it('saves the pick, and goes back to what is saved when the save fails', async () => {
    const sent: unknown[] = [];
    let fail = false;
    const onchanged = vi.fn();
    gql.mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
      if (!isUpdate(vars)) return { channelWebhooks: [] };
      sent.push(vars.input);
      if (fail) throw new Error('nope');
      return { updateChannelSettings: { activeSetId: null, allowPersonalEmotes: false, modifiers: (vars.input as { modifiers: string }).modifiers } };
    });
    render(ChannelSettings, { entry: entry(), onchanged });
    const group = screen.getByRole('radiogroup', { name: 'Emote modifiers in your chat' });
    const option = (name: string) => [...group.querySelectorAll('[role="radio"]')].find((r) => r.textContent?.includes(name)) as HTMLElement;
    await fireEvent.click(option('Still only'));
    await vi.waitFor(() => expect(option('Still only').getAttribute('aria-checked')).toBe('true'));
    expect(sent).toEqual([{ modifiers: 'STILL' }]);
    expect(onchanged).toHaveBeenCalledWith(false);
    fail = true;
    await fireEvent.click(option('Off'));
    await vi.waitFor(() => expect(sent).toHaveLength(2));
    await vi.waitFor(() => expect(option('Still only').getAttribute('aria-checked')).toBe('true'));
  });
});

describe('what an editor sees', () => {
  it('with Sets only: the active set, not the other settings', () => {
    render(ChannelSettings, { entry: entry(['SETS']) });
    expect(screen.getByRole('combobox', { name: 'Active set' })).toBeTruthy();
    expect(screen.queryByRole('checkbox', { name: 'Personal emotes' })).toBeNull();
    expect(screen.queryByRole('radiogroup')).toBeNull();
  });
  it('with Channel settings: everything, in their words for someone else’s chat', () => {
    gql.mockResolvedValue({ channelWebhooks: [] });
    render(ChannelSettings, { entry: entry(['CHANNELS']) });
    expect(screen.getByRole('combobox', { name: 'Active set' })).toBeTruthy();
    expect(screen.getByRole('radiogroup', { name: 'Emote modifiers in this chat' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Manage' })).toBeTruthy();
  });
});
