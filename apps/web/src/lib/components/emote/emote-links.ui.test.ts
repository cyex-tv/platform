// More → Copy image link: the emote's CDN files by format and size (no GIF, the CDN has none);
// a row copies its direct link, so it embeds as just the emote. Animated emotes pick Animated or Still.
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import EmoteActions from '../EmoteActions.svelte';
import type { PageEmote } from './emote-page';

const m = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: m.gql, onSignedOut: () => () => {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/emotes/E1') } }));

const file = (scale: number, format: 'WEBP' | 'AVIF', isStatic = false) => ({
  name: `${scale}x${isStatic ? '_static' : ''}.${format.toLowerCase()}`, format, scale, width: 32 * scale, height: 32 * scale, size: 900 * scale, isStatic,
});
const moving = [1, 4].flatMap((s) => [file(s, 'WEBP'), file(s, 'WEBP', true), file(s, 'AVIF', true)]);
const still = [1, 4].flatMap((s) => [file(s, 'WEBP'), file(s, 'AVIF')]);
const picture = (animated: boolean) => ({ host: 'https://cdn.example/emote/1', animated, files: (animated ? moving : still) as PageEmote['files'] });

async function openLinks(animated: boolean) {
  const user = userEvent.setup();
  render(EmoteActions, { emoteId: 'E1', name: 'fern yawn', picture: picture(animated), addable: false, reportable: false });
  await user.click(screen.getByRole('button', { name: /more/i }));
  await user.click(screen.getByRole('button', { name: /copy image link/i }));
  return user;
}
const rows = () => [...document.querySelectorAll<HTMLButtonElement>('.links button.opt')];

beforeEach(() => {
  m.gql.mockReset().mockImplementation(() => new Promise(() => {}));
});

describe('Copy image link', () => {
  it('a still emote: WebP and AVIF sizes, no GIF; a row copies its CDN link and says so', async () => {
    const user = await openLinks(false);
    expect([...document.querySelectorAll('.links .head')].map((e) => e.textContent)).toEqual(['WebP', 'AVIF']);
    expect(rows().map((b) => b.dataset.url)).toEqual([
      'https://cdn.example/emote/1/1x.webp', 'https://cdn.example/emote/1/4x.webp',
      'https://cdn.example/emote/1/1x.avif', 'https://cdn.example/emote/1/4x.avif',
    ]);
    expect(screen.queryByRole('radiogroup', { name: 'Type' })).toBeNull();
    await user.click(rows()[1]);
    // userEvent's clipboard stands in for the browser's.
    expect(await navigator.clipboard.readText()).toBe('https://cdn.example/emote/1/4x.webp');
    expect(rows()[1].textContent).toMatch(/Copied/);
  });

  it('an animated emote links the moving WebP, or a still frame when asked', async () => {
    const user = await openLinks(true);
    expect(rows().map((b) => b.dataset.url)).toEqual(['https://cdn.example/emote/1/1x.webp', 'https://cdn.example/emote/1/4x.webp']);
    await user.click(screen.getByRole('radio', { name: 'Still frame' }));
    expect(rows().map((b) => b.dataset.url)).toContain('https://cdn.example/emote/1/4x_static.webp');
    expect(rows().map((b) => b.dataset.url)).toContain('https://cdn.example/emote/1/4x_static.avif');
  });

  it('Back returns to the menu', async () => {
    const user = await openLinks(false);
    await user.click(screen.getByRole('button', { name: 'Copy image link' }));
    expect(screen.getByRole('button', { name: /^copy link$/i })).toBeTruthy();
  });
});

describe('More → Copy emote ID and Copy name', () => {
  it('copy the id and the name, each with its own copied label', async () => {
    const user = userEvent.setup();
    render(EmoteActions, { emoteId: 'E1', name: 'fern yawn', picture: picture(false), addable: false, reportable: false });
    await user.click(screen.getByRole('button', { name: /more/i }));
    await user.click(screen.getByRole('button', { name: 'Copy emote ID' }));
    expect(await navigator.clipboard.readText()).toBe('E1');
    expect(await screen.findByRole('button', { name: 'ID copied' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Copy name' }));
    expect(await navigator.clipboard.readText()).toBe('fern yawn');
    expect(await screen.findByRole('button', { name: 'Name copied' })).toBeTruthy();
  });
});
