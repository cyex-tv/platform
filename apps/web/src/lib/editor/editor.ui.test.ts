// The upload dialog's two modes (owner, 2026/11/26): Quick upload and the emote editor. The
// editor's decoding and encoding (media.ts, a worker in the browser) are stood in for here; the
// real ones run in dev/e2e/emote-editor.mjs. What's checked: switching keeps both sides, a video
// in Quick upload offers "Open in editor", an MP4 opens as its frames with a seamless loop, the
// upload rules gate "Continue to upload" and their fixes work, and the result lands in the form.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { sniff } from './sniff';
import { delaysAtFps } from './timing';

const { encodedSize, imports } = vi.hoisted(() => ({ encodedSize: { n: 120_000 }, imports: { n: 0 } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/') } }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: () => new Promise(() => {}),
  // The public limits too: the built-in numbers stand, whatever API this machine can reach.
  gqlPublic: () => new Promise(() => {}),
  onSignedOut: () => () => {},
}));
// The browser's decoders: an MP4 is 30 frames of 96 × 64 at 30 fps; a GIF 4 frames of 1200 × 300.
vi.mock('./media', () => ({
  Cancelled: class extends Error {},
  canEncodeWebp: async () => true,
  importFile: async (file: File) => {
    imports.n++;
    // jsdom's File can't be read; the fixture's bytes are checked with the real sniffer below.
    const kind = file.name.endsWith('.mp4') ? 'mp4' : 'gif';
    const [w, h, n, delays] = kind === 'mp4' ? [96, 64, 30, delaysAtFps(30, 30, 1000)] : [1200, 300, 4, [10, 10, 10, 10]];
    const bitmaps = Array.from({ length: n }, () => ({ width: w, height: h, close() {} }));
    return { kind, width: w, height: h, scaledWidth: w, scaledHeight: h, frames: n, bitmaps, delays };
  },
  encodeDoc: async () => new Blob([new Uint8Array(encodedSize.n)], { type: 'image/webp' }),
}));

URL.createObjectURL = () => 'blob:x';
URL.revokeObjectURL = () => {};
globalThis.createImageBitmap = (async () => ({ width: 64, height: 64, close() {} })) as unknown as typeof createImageBitmap;
HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};
// jsdom has no 2D canvas: one that takes every call and measures text as 10 px a letter.
const ctx = new Proxy({} as Record<string | symbol, unknown>, {
  get: (t, k) => (k === 'measureText' ? (s: string) => ({ width: s.length * 10 }) : k in t ? t[k] : () => ({})),
  set: (t, k, v) => ((t[k] = v), true),
});
HTMLCanvasElement.prototype.getContext = (() => ctx) as unknown as typeof HTMLCanvasElement.prototype.getContext;

const mp4 = () => new File([readFileSync(resolve('dev/e2e/fixtures/loop.mp4'))], 'loop.mp4', { type: 'video/mp4' });
const gif = () => new File([new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])], 'wide.gif', { type: 'image/gif' });

async function dialog() {
  const { upload } = await import('$lib/upload/upload.svelte');
  upload.open = true;
  const { default: UploadDialog } = await import('$lib/upload/UploadDialog.svelte');
  render(UploadDialog);
  return document.querySelector('dialog')!;
}
const mode = (name: string) => screen.getByRole('radio', { name });
const drop = (el: Element, files: File[]) => fireEvent.drop(el, { dataTransfer: { files } });

// Both are compiled on their first import, which takes seconds on a busy machine: not in a test's own time.
beforeAll(async () => {
  await import('$lib/upload/UploadDialog.svelte');
  await import('./Editor.svelte');
}, 60_000);

beforeEach(() => {
  encodedSize.n = 120_000;
  imports.n = 0;
});

describe('the upload dialog’s modes', () => {
  it('switches to the editor and back, keeping the form', async () => {
    await dialog();
    expect(mode('Quick upload').getAttribute('aria-checked')).toBe('true');
    const name = screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement;
    await fireEvent.input(name, { target: { value: 'catJAM' } });
    await fireEvent.click(mode('Editor'));
    // The editor is loaded on first use; on a busy machine that first load takes over a second.
    expect(await screen.findByText('Drop a picture or video here', {}, { timeout: 5000 })).toBeTruthy();
    // Same dialog, same size: only the mode changes, nothing that resizes it.
    expect(document.querySelector('dialog')!.dataset.mode).toBe('editor');
    expect(document.querySelector('dialog')!.classList.contains('wide')).toBe(false);
    await fireEvent.click(mode('Quick upload'));
    expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('catJAM');
    // The editor stays mounted (hidden), so its work is kept.
    expect(document.querySelector('.ed')).toBeTruthy();
  });

  it('knows the MP4 fixture and a GIF from their bytes', () => {
    expect(sniff(new Uint8Array(readFileSync(resolve('dev/e2e/fixtures/loop.mp4'))))).toBe('mp4');
    expect(sniff(new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0, 0, 0, 0, 0, 0]))).toBe('gif');
  });

  it('offers Open in editor for an MP4, which opens as 30 frames looping in exactly 1 s', async () => {
    const d = await dialog();
    await drop(d, [mp4()]);
    const open = await screen.findByRole('button', { name: 'Open in editor' });
    expect(open.classList.contains('primary')).toBe(true);
    await fireEvent.click(open);
    await waitFor(() => expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 30'));
    expect(mode('Editor').getAttribute('aria-checked')).toBe('true');
    expect(document.querySelector('.tl .len')?.textContent?.trim()).toBe('1 s');
    const delays = [...document.querySelectorAll('.tl .item .d')].map((x) => Number(x.textContent));
    expect(delays.length).toBeGreaterThan(2); // only the frames in view are drawn
    expect(delays.every((x) => x === 33 || x === 34)).toBe(true);
  });

  it('gates Continue on the rules, fixes them in one click, and hands the result to the form', async () => {
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here');
    await drop(d, [gif()]);
    await waitFor(() => expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 4'));
    const cont = () => screen.getByTestId('editor-continue') as HTMLButtonElement;
    const rule = (id: string) => document.querySelector(`.rule[data-rule="${id}"]`)!;
    // 1200 × 300 at 10 ms a frame: too big a side and too fast.
    expect(rule('side').classList.contains('fail')).toBe(true);
    // Only the five rules are listed: the pixel budget is checked but not shown.
    expect(document.querySelector('.rule[data-rule="pixels"]')).toBeNull();
    expect([...document.querySelectorAll('.rule .name')].map((n) => n.firstChild?.textContent)).toEqual(['Size', 'Aspect ratio', 'Frames', 'Frame rate', 'File size']);
    expect(rule('fps').classList.contains('fail')).toBe(true);
    expect(cont().disabled).toBe(true);
    await fireEvent.click(within(rule('side') as HTMLElement).getByRole('button', { name: 'Fit to 1.000 px' }));
    await fireEvent.click(within(rule('fps') as HTMLElement).getByRole('button', { name: 'Limit to 50 fps' }));
    expect(rule('side').classList.contains('pass')).toBe(true);
    expect(rule('side').textContent).toContain('1.000 × 250 px');
    expect(rule('fps').classList.contains('pass')).toBe(true);
    // The size is the encoded file's: pending until it is encoded, then it passes.
    await waitFor(() => expect(rule('bytes').classList.contains('pass')).toBe(true), { timeout: 3000 });
    expect(cont().disabled).toBe(false);
    // Undo brings the failure back (and the gate with it).
    await fireEvent.click(screen.getByRole('button', { name: /^Undo Limit to 50 fps/ }));
    expect(rule('fps').classList.contains('fail')).toBe(true);
    expect(cont().disabled).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: /^Redo Limit to 50 fps/ }));
    await waitFor(() => expect(cont().disabled).toBe(false), { timeout: 3000 });
    await fireEvent.click(cont());
    await waitFor(() => expect(mode('Quick upload').getAttribute('aria-checked')).toBe('true'));
    await waitFor(() => expect(document.querySelector('.meta')?.textContent).toMatch(/wide\.webp/));
  });

  it('fails the size rule on a file over 8 MB', async () => {
    encodedSize.n = 9 * 1024 * 1024;
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here');
    await drop(d, [mp4()]);
    await waitFor(() => expect(document.querySelector('.rule[data-rule="bytes"]')?.classList.contains('fail')).toBe(true), { timeout: 3000 });
    expect(document.querySelector('.rule[data-rule="bytes"]')?.textContent).toContain('Scale to 75%');
    expect((screen.getByTestId('editor-continue') as HTMLButtonElement).disabled).toBe(true);
  });

  it('asks before another file replaces the edits', async () => {
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here');
    await drop(d, [gif()]);
    await waitFor(() => expect(document.querySelector('.tl .pos')).toBeTruthy());
    await fireEvent.click(screen.getByRole('button', { name: 'Reverse' }));
    await drop(d, [mp4()]);
    expect(await screen.findByRole('alertdialog')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 4');
    expect(imports.n).toBe(1);
  });

  it('stretches freely to any shape and blocks Continue outside 1:8 to 4:1, saying why', async () => {
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here');
    await drop(d, [mp4()]);
    await waitFor(() => expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 30'));
    const rule = (id: string) => document.querySelector(`.rule[data-rule="${id}"]`)!;
    const cont = () => screen.getByTestId('editor-continue') as HTMLButtonElement;
    // Proportions are free by default: the height changes alone.
    expect(screen.getByRole('button', { name: 'Lock proportions' }).getAttribute('aria-pressed')).toBe('false');
    const height = screen.getByRole('textbox', { name: 'Height in px' });
    await fireEvent.input(height, { target: { value: '769' } });
    await fireEvent.blur(height);
    expect((screen.getByRole('textbox', { name: 'Width in px' }) as HTMLInputElement).value).toBe('96');
    expect(rule('aspect').classList.contains('fail')).toBe(true);
    expect(rule('aspect').textContent).toContain('too tall: at most 1:8');
    expect(screen.getByTestId('shape-line').textContent).toContain('can’t upload');
    expect(cont().disabled).toBe(true);
    expect(document.querySelector('.end .state')?.textContent).toContain('Fix 1 issue to continue');
    // 96 × 768 is exactly 1:8: it passes.
    await fireEvent.input(height, { target: { value: '768' } });
    await fireEvent.blur(height);
    expect(rule('aspect').classList.contains('pass')).toBe(true);
    await waitFor(() => expect(cont().disabled).toBe(false), { timeout: 3000 });
    // Too wide, then the one-click fix.
    const width = screen.getByRole('textbox', { name: 'Width in px' });
    await fireEvent.input(width, { target: { value: '1000' } });
    await fireEvent.blur(width);
    await fireEvent.input(height, { target: { value: '100' } });
    await fireEvent.blur(height);
    expect(rule('aspect').textContent).toContain('too wide (max 4:1)');
    await fireEvent.click(within(rule('aspect') as HTMLElement).getByRole('button', { name: 'Crop to 4:1' }));
    expect(rule('aspect').classList.contains('pass')).toBe(true);
  });

  it('has a speed control from 0% to 2000%, 100% by default; 0% uploads a still', async () => {
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here');
    await drop(d, [mp4()]);
    await waitFor(() => expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 30'));
    const pct = screen.getByRole('textbox', { name: 'Speed in percent' }) as HTMLInputElement;
    expect(pct.value).toBe('100');
    expect((screen.getByRole('slider', { name: 'Speed' }) as HTMLInputElement).value).toBe('500');
    expect(document.querySelector('.tl .len')?.textContent?.trim()).toBe('1 s');
    // 200%: half a second a loop, the same 30 frames (16 or 17 ms would be over 50 fps, so they merge).
    await fireEvent.input(pct, { target: { value: '200' } });
    await fireEvent.keyDown(pct, { key: 'Enter' });
    expect(document.querySelector('.tl .len')?.textContent?.trim()).toBe('0,5 s');
    expect(document.querySelector('.spdnote')?.textContent).toMatch(/of 30 frames will upload/);
    expect(document.querySelector('.rule[data-rule="fps"]')?.classList.contains('pass')).toBe(true);
    // 0%: frozen, a still of the frame on show; play is off.
    await fireEvent.input(pct, { target: { value: '0' } });
    await fireEvent.keyDown(pct, { key: 'Enter' });
    expect(document.querySelector('.spdnote')?.textContent).toContain('Uploads as a still picture of frame 1');
    expect(document.querySelector('.rule[data-rule="frames"] .val')?.textContent?.trim()).toBe('1');
    expect((screen.getByRole('button', { name: 'Play' }) as HTMLButtonElement).disabled).toBe(true);
    // Over 2000% is held at 2000%; the 100% button goes back.
    await fireEvent.input(pct, { target: { value: '5000' } });
    await fireEvent.keyDown(pct, { key: 'Enter' });
    expect(pct.value).toBe('2000');
    await fireEvent.click(screen.getByRole('button', { name: 'Reset speed to 100%' }));
    expect(pct.value).toBe('100');
  });

  /** Opens the editor with the 4-frame GIF, 1200 × 300, on a 1200 × 600 stage. */
  async function opened() {
    const d = await dialog();
    await fireEvent.click(mode('Editor'));
    await screen.findByText('Drop a picture or video here', {}, { timeout: 5000 });
    await drop(d, [gif()]);
    await waitFor(() => expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 4'));
    const stage = document.querySelector<HTMLElement>('.stage .hit')!;
    stage.setPointerCapture = () => {};
    return stage;
  }
  const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement;
  async function stroke(stage: HTMLElement, tool: string, from: [number, number], to: [number, number]) {
    await fireEvent.click(button(tool));
    const at = ([clientX, clientY]: [number, number]) => ({ pointerId: 1, button: 0, clientX, clientY });
    await fireEvent(stage, new MouseEvent('pointerdown', { bubbles: true, ...at(from) }));
    await fireEvent(stage, new MouseEvent('pointermove', { bubbles: true, ...at(to) }));
    await fireEvent(stage, new MouseEvent('pointerup', { bubbles: true, ...at(to) }));
  }
  const undo = () => document.querySelector('.hist button')!.getAttribute('aria-label');

  it('picks a new shape, edits it with the settings and the keys, and undoes it all', async () => {
    const stage = await opened();
    await stroke(stage, 'Rectangle', [0, 0], [40, 30]);
    expect(undo()).toBe('Undo Draw a rectangle');
    // Picked: its settings are live.
    expect(button('Delete drawing').disabled).toBe(false);
    const soft = screen.getByRole('slider', { name: 'Softness' });
    await fireEvent.input(soft, { target: { value: '9' } });
    expect(undo()).toBe('Undo Draw a rectangle'); // still sliding: no step yet
    await fireEvent.change(soft, { target: { value: '9' } });
    expect(undo()).toBe('Undo Softness');
    await fireEvent.click(screen.getByRole('radio', { name: 'Both' }));
    expect(undo()).toBe('Undo Fill and outline');
    const code = screen.getByRole('textbox', { name: 'Color code' });
    await fireEvent.input(code, { target: { value: '0f0' } });
    await fireEvent.keyDown(code, { key: 'Enter' });
    expect((code as HTMLInputElement).value).toBe('#00ff00');
    expect(undo()).toBe('Undo Color');
    await fireEvent.keyDown(stage, { key: 'd', ctrlKey: true });
    expect(undo()).toBe('Undo Duplicate drawing');
    await fireEvent.keyDown(stage, { key: '[', ctrlKey: true });
    expect(undo()).toBe('Undo Send drawing back');
    await fireEvent.keyDown(stage, { key: 'Delete' });
    expect(undo()).toBe('Undo Delete drawing');
    for (let i = 0; i < 7; i++) await fireEvent.keyDown(stage, { key: 'z', ctrlKey: true });
    expect(undo()).toBe('Undo');
  });

  it('edits a drawing on this frame only, leaving it as it was on the others', async () => {
    const stage = await opened();
    await stroke(stage, 'Line', [0, 0], [40, 30]);
    const edit = () => within(screen.getByRole('radiogroup', { name: 'Edit' }));
    await fireEvent.click(edit().getByRole('radio', { name: 'This frame' }));
    await fireEvent.change(screen.getByRole('slider', { name: 'Opacity' }), { target: { value: '40' } });
    expect((screen.getByRole('textbox', { name: 'Opacity in %' }) as HTMLInputElement).value).toBe('40');
    expect(within(screen.getByRole('radiogroup', { name: 'Show on' })).getByRole('radio', { name: 'This frame' }).getAttribute('aria-checked')).toBe('true');
    // The next frame still has the first line, on the three other frames.
    await fireEvent.click(button('Next frame'));
    await fireEvent.click(button('Select and move'));
    await fireEvent.keyDown(stage, { key: 'Escape' });
    const rows = [...document.querySelectorAll('.opts .row')].map((r) => r.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows).toEqual(['Line 3 frames']);
  });

  it('picks a range by tapping, which edits then cover, and trims to it', async () => {
    await opened();
    const checked = () => within(screen.getByRole('radiogroup', { name: 'Edit' })).getAllByRole('radio').find((r) => r.getAttribute('aria-checked') === 'true')?.textContent?.trim();
    expect(checked()).toBe('All frames');
    await fireEvent.click(button('Select a range'));
    await fireEvent.click(screen.getByRole('option', { name: /^Frame 3,/ }));
    expect(checked()).toBe('3 frames');
    const delay = screen.getByRole('textbox', { name: 'Delay in ms' });
    await fireEvent.input(delay, { target: { value: '70' } });
    await fireEvent.keyDown(delay, { key: 'Enter' });
    expect([...document.querySelectorAll('.tl .item .d')].map((x) => x.textContent)).toEqual(['70', '70', '70']); // the fourth isn't in view
    expect(undo()).toBe('Undo Set delay to 70 ms');
    await fireEvent.click(button('Flip horizontally'));
    expect(undo()).toBe('Undo Flip horizontally on 3 frames');
    await fireEvent.click(button('Keep only selected frames'));
    expect(document.querySelector('.tl .pos')?.textContent?.trim()).toBe('1 / 3');
    // Let go of the frames: edits cover all of them again.
    expect(checked()).toBe('All frames');
  });
});
