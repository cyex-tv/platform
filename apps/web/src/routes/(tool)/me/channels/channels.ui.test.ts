import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/me/channels') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const channel = { platform: 'TWITCH', platformChannelId: 'c1', login: 'ana', activeSetId: null, allowPersonalEmotes: false, modifiers: 'ALL', account: { id: 'A', displayName: 'Ana' } };

describe('channel controls while a save is on its way', () => {
  it('stay focusable (aria-disabled, not disabled) so keyboard focus survives the save', async () => {
    let finish!: (v: unknown) => void;
    gql.mockImplementation((_q: unknown, vars: Record<string, unknown>) =>
      vars && 'input' in vars ? new Promise((r) => (finish = r)) : Promise.resolve({ myChannels: [channel], mySets: [], editorOf: [], editorChannels: [], editorSets: [] }),
    );
    render(Page);
    const sw = (await screen.findByRole('checkbox')) as HTMLInputElement;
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
    gql.mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
      if (!vars || !('input' in vars)) return { myChannels: [{ ...channel }], mySets: [], editorOf: [], editorChannels: [], editorSets: [] };
      sent.push(vars.input);
      if (fail) throw new Error('nope');
      return { updateChannelSettings: { activeSetId: null, allowPersonalEmotes: false, modifiers: (vars.input as { modifiers: string }).modifiers } };
    });
    render(Page);
    const group = await screen.findByRole('radiogroup', { name: 'Emote modifiers in your chat' });
    const option = (name: string) => [...group.querySelectorAll('[role="radio"]')].find((r) => r.textContent?.includes(name)) as HTMLElement;
    expect(option('All').getAttribute('aria-checked')).toBe('true');
    await fireEvent.click(option('Still only'));
    await vi.waitFor(() => expect(option('Still only').getAttribute('aria-checked')).toBe('true'));
    expect(sent).toEqual([{ modifiers: 'STILL' }]);
    fail = true;
    await fireEvent.click(option('Off'));
    await vi.waitFor(() => expect(sent).toHaveLength(2));
    await vi.waitFor(() => expect(option('Still only').getAttribute('aria-checked')).toBe('true'));
  });
});

describe('channels page frame', () => {
  it('sits in your area’s Workspace: the rail with Channels current, and its own panel', async () => {
    const { session } = await import('$lib/tool/session.svelte');
    session.me = { id: 'ME', identities: [{ displayName: 'ana', platform: 'TWITCH' }], permissions: [] } as unknown as typeof session.me;
    gql.mockImplementation(async () => ({ myChannels: [channel], mySets: [], editorOf: [], editorChannels: [], editorSets: [], profile: null }));
    render(Page);
    const rail = (await screen.findAllByRole('navigation', { name: 'Your account' }))[0];
    const current = rail.querySelector('[aria-current="page"]');
    expect(current?.textContent).toContain('Channels');
    expect(rail.querySelector('a[href="/users/ME/overview"]')).toBeTruthy();
    const panel = screen.getByRole('complementary', { name: 'About your channels' });
    expect(panel.textContent).toContain('Active sets');
    session.me = null;
  });
});
