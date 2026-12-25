// The upload dialog's form (owner, 2026/11/22): one image, a name and tags, the two flags a
// creator sets (Overlaying and Private; no Unlisted, no NSFW), the rules box, Discard and Upload
// on the left; a large drop zone with Browse files and our limits on the right.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import UploadDropHarness from '../test/UploadDropHarness.svelte';
import { session } from '$lib/tool/session.svelte';

const { guard, uploadEmote, goto } = vi.hoisted(() => ({
  guard: { fn: null as null | ((n: unknown) => void) },
  uploadEmote: vi.fn(),
  goto: vi.fn(),
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
// jsdom loads no pictures, so the AVIF probe would never answer: each test says what it finds.
const browser = vi.hoisted(() => ({ avif: false }));
vi.mock('$lib/avif-support', async (orig) => ({ ...(await orig<typeof import('$lib/avif-support')>()), checkAvif: async () => browser.avif }));
vi.mock('$app/navigation', () => ({ goto: (...a: unknown[]) => goto(...a), beforeNavigate: (f: (n: unknown) => void) => (guard.fn = f) }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search') } }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: () => new Promise(() => {}),
  uploadEmote: (...a: unknown[]) => uploadEmote(...a),
  onSignedOut: () => () => {},
}));
URL.createObjectURL = () => 'blob:x';
URL.revokeObjectURL = () => {};
// jsdom has no image decoding: every picked image reads as 64 × 64.
globalThis.createImageBitmap = (async () => ({ width: 64, height: 64, close() {} })) as unknown as typeof createImageBitmap;
HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};

const png = (name = 'cat.png') => new File([new Uint8Array(40)], name, { type: 'image/png', lastModified: 1 });
const drop = (el: Element, files: File[]) => fireEvent.drop(el, { dataTransfer: { files } });
const name = () => screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement;

beforeEach(() => {
  uploadEmote.mockReset();
  goto.mockReset();
  session.me = null;
});

describe('upload form fields', () => {
  it('has name, tags, Overlaying and Private, the rules box, Discard, Upload, Browse files and the limits', () => {
    render(UploadDropHarness);
    expect(name()).toBeTruthy();
    expect(screen.getByLabelText('Tags')).toBeTruthy();
    expect(screen.getByRole('checkbox', { name: /Overlaying/ })).toBeTruthy();
    expect(screen.getByRole('checkbox', { name: /Private/ })).toBeTruthy();
    const rules = screen.getByRole('link', { name: /rules and guidelines/ });
    expect([rules.getAttribute('href'), rules.getAttribute('target')]).toEqual(['/guidelines', '_blank']);
    expect(screen.getByRole('checkbox', { name: /I accept the rules and guidelines/ })).toBeTruthy();
    for (const b of ['Discard', 'Upload', 'Browse files']) expect(screen.getByRole('button', { name: b })).toBeTruthy();
    const limits = screen.getByRole('list', { name: 'Limits' }).textContent ?? '';
    expect(limits).toMatch(/8 MB/);
    expect(limits).toMatch(/1000 × 1000 px/);
    expect(limits).toMatch(/128 px tall/);
  });

  it('offers no NSFW and no Unlisted', () => {
    render(UploadDropHarness);
    expect(document.body.textContent).not.toMatch(/NSFW|Unlisted|Visibility/);
    expect(screen.queryByRole('radiogroup')).toBeNull();
  });

  it('says every upload is unlisted and goes to review, and offers no listing choice', () => {
    render(UploadDropHarness);
    const note = screen.getByTestId('review-note').textContent ?? '';
    expect(note).toMatch(/unlisted and goes to review/);

    expect(screen.getAllByRole('checkbox').map((c) => c.getAttribute('data-testid') ?? 'other')).toEqual(['flag-overlaying', 'flag-private', 'accept-rules']);
  });
});

describe('upload form drops', () => {
  it('a dropped image goes in once, with its name from the file', async () => {
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png('fern_wave.png')]);
    expect(name().value).toBe('fern_wave');
    expect(screen.getByRole('button', { name: 'Replace image' })).toBeTruthy();
  });

  it('an image dropped elsewhere on the dialog goes in too; of several, the first', async () => {
    render(UploadDropHarness);
    await drop(screen.getByTestId('outer'), [png('one.png'), png('two.png')]);
    expect(name().value).toBe('one');
    expect(document.body.textContent).toMatch(/Only one image at a time/);
  });

  it('a typed name stays when another image replaces the first', async () => {
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png('a.png')]);
    await fireEvent.input(name(), { target: { value: 'myName' } });
    await drop(document.querySelector('.drop')!, [png('b.png')]);
    expect(name().value).toBe('myName');
  });

  it('Discard empties the form', async () => {
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png()]);
    await fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await fireEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Discard' }));
    expect(name().value).toBe('');
    expect(screen.getByRole('button', { name: 'Browse files' })).toBeTruthy();
  });
});

describe('upload form guards and hints', () => {
  it('Discard asks before clearing a picked image', async () => {
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png()]);
    await fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    expect(name().value).toBe('cat');
    await fireEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Discard' }));
    expect(name().value).toBe('');
  });

  it('hints, without blocking, when the picture is under 32 px tall', async () => {
    const real = globalThis.createImageBitmap;
    globalThis.createImageBitmap = (async () => ({ width: 20, height: 20, close() {} })) as unknown as typeof createImageBitmap;
    try {
      render(UploadDropHarness);
      await drop(document.querySelector('.drop')!, [png()]);
      expect((await screen.findByTestId('small-note')).textContent).toMatch(/only 20 px tall.*still upload/);
      expect(screen.queryByRole('alert')).toBeNull();
    } finally {
      globalThis.createImageBitmap = real;
    }
  });

  it('says the name limit when pasted text reaches it', async () => {
    render(UploadDropHarness);
    expect(screen.queryByText('Up to 100 characters.')).toBeNull();
    await fireEvent.input(name(), { target: { value: 'a'.repeat(100) } });
    expect(screen.getByText('Up to 100 characters.')).toBeTruthy();
  });
});

describe('upload form sends', () => {
  it('sends Overlaying and Private as the flags, never NSFW or unlisted', async () => {
    session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
    uploadEmote.mockResolvedValue({ id: 'E9', name: 'cat', state: 'PENDING' });
    const user = userEvent.setup();
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png()]);
    await user.click(screen.getByRole('checkbox', { name: /Overlaying/ }));
    await user.click(screen.getByRole('checkbox', { name: /Private/ }));
    await user.click(screen.getByRole('checkbox', { name: /I accept/ }));
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    await waitFor(() => expect(uploadEmote).toHaveBeenCalled());
    const [, sentName, tags, flags] = uploadEmote.mock.calls[0];
    expect([sentName, tags, flags]).toEqual(['cat', [], { zeroWidth: true, visibility: 'PRIVATE', keepUnlisted: false }]);
    await waitFor(() => expect(goto).toHaveBeenCalledWith('/me/emotes/E9'));
  });

  it('asks for the rules box before uploading', async () => {
    const user = userEvent.setup();
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png()]);
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    // Nothing is added to the form: the line flashes red once, again on every try, and screen readers hear why.
    const line = document.querySelector('.accept')!;
    expect(screen.getByRole('alert').className).toMatch(/sr-only/);
    await waitFor(() => expect(line.classList.contains('flash')).toBe(true));
    await fireEvent.animationEnd(line);
    expect(line.classList.contains('flash')).toBe(false);
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    await waitFor(() => expect(line.classList.contains('flash')).toBe(true));
    expect(uploadEmote).not.toHaveBeenCalled();
  });
});

describe('upload form leave guard', () => {
  const unload = () => {
    const e = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  };

  it('asks before the tab closes while an image waits, not when empty; moving between pages keeps it', async () => {
    render(UploadDropHarness);
    expect(unload()).toBe(false);
    await drop(document.querySelector('.drop')!, [png()]);
    expect(unload()).toBe(true);
    const cancel = vi.fn();
    guard.fn!({ cancel, willUnload: false, to: { url: new URL('http://localhost/me') } });
    expect(cancel).not.toHaveBeenCalled();
  });
});

describe('upload form duplicate check', () => {
  const match = (id: string, name: string, owner: string, similarity: number) => ({
    id,
    name,
    owner,
    similarity,
    host: `https://cdn.test/emotes/${id}`,
    animated: false,
    files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }],
  });
  const fill = async (user: ReturnType<typeof userEvent.setup>) => {
    session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
    render(UploadDropHarness);
    await drop(document.querySelector('.drop')!, [png()]);
    await user.click(screen.getByRole('checkbox', { name: /I accept/ }));
    await user.click(screen.getByRole('button', { name: 'Upload' }));
  };

  it('warns "Looks like an existing emote" with up to 3 previews, and Upload anyway dismisses it and sends again', async () => {
    const { ApiError } = await import('$lib/api');
    uploadEmote.mockRejectedValueOnce(
      new ApiError('This looks like an existing emote.', 'looks_like_existing', [match('A1', 'catJAM', 'Fern', 94), match('A2', 'catJAM2', 'Moss', 91)]),
    );
    uploadEmote.mockResolvedValueOnce({ id: 'E9', name: 'cat', state: 'PENDING' });
    const user = userEvent.setup();
    await fill(user);
    const warning = await screen.findByTestId('looks-like');
    expect(warning.textContent).toMatch(/Looks like an existing emote/);
    const links = within(warning).getAllByRole('link');
    expect(links.map((a) => a.getAttribute('href'))).toEqual(['/emotes/A1', '/emotes/A2']);
    expect(warning.textContent).toMatch(/catJAM.*by Fern.*94%/);
    expect(goto).not.toHaveBeenCalled();
    // The first send did not confirm; the second does.
    expect(uploadEmote.mock.calls[0][3]).not.toHaveProperty('uploadAnyway');
    await user.click(within(warning).getByRole('button', { name: 'Upload anyway' }));
    await waitFor(() => expect(uploadEmote).toHaveBeenCalledTimes(2));
    expect(uploadEmote.mock.calls[1][3]).toMatchObject({ uploadAnyway: true });
    await waitFor(() => expect(goto).toHaveBeenCalledWith('/me/emotes/E9'));
    expect(screen.queryByTestId('looks-like')).toBeNull();
  });

  it('shows nothing when the upload goes through, and an identical picture is refused with its match and no Upload anyway', async () => {
    const { ApiError } = await import('$lib/api');
    uploadEmote.mockRejectedValueOnce(new ApiError('This image is already an emote on cyex.tv, so it can’t be uploaded again.', 'duplicate_emote', [match('A1', 'catJAM', 'Fern', 100)]));
    const user = userEvent.setup();
    await fill(user);
    expect((await screen.findByRole('alert')).textContent).toMatch(/already an emote/);
    expect(screen.queryByTestId('looks-like')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Upload anyway' })).toBeNull();
    expect(screen.getByRole('link', { name: /catJAM/ }).getAttribute('href')).toBe('/emotes/A1');
  });
});

describe('upload form and AVIF', () => {
  // The start of an AVIF file: enough to know it by, with no header to read.
  const avif = () => new File([new Uint8Array([0, 0, 0, 16, 102, 116, 121, 112, 97, 118, 105, 102, 0, 0, 0, 0])], 'cat.avif', { lastModified: 1 });

  it('takes one the system gave no type, typed from its bytes', async () => {
    const { container } = render(UploadDropHarness);
    await drop(container.querySelector('.drop')!, [avif()]);
    await waitFor(() => expect(name().value).toBe('cat'));
    expect((await screen.findAllByText(/64 × 64/)).length).toBeGreaterThan(0);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('refuses a broken one in a browser that decodes AVIF', async () => {
    const decode = globalThis.createImageBitmap;
    globalThis.createImageBitmap = (() => Promise.reject(new Error('broken'))) as typeof createImageBitmap;
    browser.avif = true;
    try {
      const { container } = render(UploadDropHarness);
      await drop(container.querySelector('.drop')!, [avif()]);
      expect((await screen.findByRole('alert')).textContent).toMatch(/Couldn’t read that file as a picture/);
      expect(screen.queryByText(/can’t preview AVIF/)).toBeNull();
    } finally {
      globalThis.createImageBitmap = decode;
      browser.avif = false;
    }
  });

  it('leaves one this browser can’t decode to the server', async () => {
    const decode = globalThis.createImageBitmap;
    globalThis.createImageBitmap = (() => Promise.reject(new Error('no decoder'))) as typeof createImageBitmap;
    try {
      const { container } = render(UploadDropHarness);
      await drop(container.querySelector('.drop')!, [avif()]);
      expect(await screen.findByText(/can’t preview AVIF/)).toBeTruthy();
      expect(screen.queryByRole('alert')).toBeNull();
    } finally {
      globalThis.createImageBitmap = decode;
    }
  });
});
