// The emote page's Download button (beside More, not in it): first the format (GIF, WebP or AVIF as
// the emote's files allow; animated emotes pick Animated or Still frame there), then the size, which
// saves `name_2x.ext`. A GIF is made in the browser. More has Delete emote for who may delete it.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import EmoteActions from '../EmoteActions.svelte';
import type { PageEmote } from './emote-page';

const m = vi.hoisted(() => ({ save: vi.fn(), saveBlob: vi.fn(), makeGif: vi.fn(), gql: vi.fn(), goto: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: m.gql, onSignedOut: () => () => {} }));
vi.mock('$app/navigation', () => ({ goto: m.goto, invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/emotes/E1') } }));
vi.mock('./download', async (orig) => ({ ...(await orig<typeof import('./download')>()), save: m.save, saveBlob: m.saveBlob, makeGif: m.makeGif }));

const file = (scale: number, format: 'WEBP' | 'AVIF', isStatic = false) => ({
  name: `${scale}x${isStatic ? '_static' : ''}.${format.toLowerCase()}`, format, scale, width: 32 * scale, height: 32 * scale, size: 900 * scale, isStatic,
});
const stillFiles = [1, 2].flatMap((s) => [file(s, 'WEBP'), file(s, 'AVIF')]);
const movingFiles = [1, 2].flatMap((s) => [file(s, 'WEBP'), file(s, 'WEBP', true), file(s, 'AVIF', true)]);
const picture = (animated: boolean) => ({ host: 'https://cdn.example/emotes/1', animated, files: (animated ? movingFiles : stillFiles) as PageEmote['files'] });

async function openDownload(animated: boolean) {
  const user = userEvent.setup();
  render(EmoteActions, { emoteId: 'E1', name: 'fern yawn', picture: picture(animated), addable: false, reportable: false });
  await user.click(screen.getByRole('button', { name: 'Download' }));
  return user;
}
const options = () => [...document.querySelectorAll('.dl button.opt .t')].map((e) => e.textContent);
const opt = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('.dl button.opt')].find((b) => b.querySelector('.t')?.textContent === t)!;

beforeEach(() => {
  m.save.mockReset().mockResolvedValue(true);
  m.saveBlob.mockReset();
  m.makeGif.mockReset();
  m.gql.mockReset().mockImplementation(() => new Promise(() => {}));
  m.goto.mockReset();
});

describe('Download', () => {
  it('is its own button; More has Copy link and no Download', async () => {
    const user = userEvent.setup();
    render(EmoteActions, { emoteId: 'E1', name: 'fern yawn', picture: picture(false), addable: false, reportable: false });
    expect(screen.getByRole('button', { name: 'Download' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /more/i }));
    expect(screen.getByRole('button', { name: /copy link/i })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /download…/i })).toBeNull();
  });

  it('a still emote: the format first (GIF, WebP, AVIF, no Type), then the size, which saves', async () => {
    const user = await openDownload(false);
    expect(options()).toEqual(['GIF', 'WebP', 'AVIF']);
    expect(screen.queryByRole('radiogroup', { name: 'Type' })).toBeNull();
    await user.click(opt('WebP'));
    expect(options()).toEqual(['1x', '2x']);
    expect(opt('2x').textContent).toMatch(/64 × 64 · 2 KB/);
    await user.click(opt('2x'));
    expect(m.save).toHaveBeenCalledWith('https://cdn.example/emotes/1/2x.webp', 'fern_yawn_2x.webp');
  });

  it('back returns to the formats', async () => {
    const user = await openDownload(false);
    await user.click(opt('AVIF'));
    await user.click(screen.getByRole('button', { name: /avif/i }));
    expect(options()).toEqual(['GIF', 'WebP', 'AVIF']);
  });

  it('an animated emote: AVIF only for the still frame; names the still file', async () => {
    const user = await openDownload(true);
    expect(options()).toEqual(['GIF', 'WebP']);
    await user.click(screen.getByRole('radio', { name: 'Still frame' }));
    expect(options()).toEqual(['GIF', 'WebP', 'AVIF']);
    await user.click(opt('AVIF'));
    await user.click(opt('1x'));
    expect(m.save).toHaveBeenCalledWith('https://cdn.example/emotes/1/1x_static.avif', 'fern_yawn_1x_still.avif');
  });

  it('GIF: says it is made here, makes it from the WebP of that size and saves name_2x.gif', async () => {
    m.makeGif.mockResolvedValue(new Blob(['GIF89a'], { type: 'image/gif' }));
    const user = await openDownload(true);
    await user.click(opt('GIF'));
    expect(screen.getByText(/converted in your browser from webp/i)).toBeTruthy();
    await user.click(opt('2x'));
    await waitFor(() => expect(m.saveBlob).toHaveBeenCalled());
    expect(m.makeGif.mock.calls[0][0]).toBe('https://cdn.example/emotes/1/2x.webp');
    expect(m.saveBlob.mock.calls[0][1]).toBe('fern_yawn_2x.gif');
    expect(m.save).not.toHaveBeenCalled();
  });

  it('GIF that fails: an inline error that points to WebP, and the sizes stay', async () => {
    m.makeGif.mockRejectedValue(new Error('cors'));
    const user = await openDownload(true);
    await user.click(opt('GIF'));
    await user.click(opt('2x'));
    expect((await screen.findByRole('alert')).textContent).toMatch(/try webp/i);
    expect(m.saveBlob).not.toHaveBeenCalled();
    expect(options()).toEqual(['1x', '2x']);
  });
});

describe('Delete emote', () => {
  const openMore = async (deletable: boolean) => {
    const user = userEvent.setup();
    render(EmoteActions, { emoteId: 'E1', name: 'fern yawn', picture: picture(false), addable: false, reportable: false, deletable, afterDelete: '/search' });
    await user.click(screen.getByRole('button', { name: /more/i }));
    return user;
  };

  it('is not offered without the right', async () => {
    await openMore(false);
    expect(screen.queryByRole('button', { name: /delete emote/i })).toBeNull();
  });

  it('arms on the first click, deletes on the second and goes back', async () => {
    const deletes = () => m.gql.mock.calls.filter((c) => String((c[0] as { loc?: { source: { body: string } } })?.loc?.source.body ?? c[0]).includes('deleteEmote'));
    m.gql.mockImplementation(async (doc: unknown) => (String((doc as { loc?: { source: { body: string } } })?.loc?.source.body ?? doc).includes('deleteEmote') ? { deleteEmote: true } : new Promise(() => {})));
    const user = await openMore(true);
    await user.click(screen.getByRole('button', { name: 'Delete emote' }));
    expect(deletes()).toHaveLength(0);
    await user.click(screen.getByRole('button', { name: 'Click again to delete' }));
    await waitFor(() => expect(m.goto).toHaveBeenCalledWith('/search', { replaceState: true }));
    expect(deletes()[0][1]).toEqual({ id: 'E1' });
  });
});
