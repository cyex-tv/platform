import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import PaintStudio from './PaintStudio.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
// jsdom loads no pictures, so the AVIF probe would never answer: each test says what it finds.
const browser = vi.hoisted(() => ({ avif: true }));
vi.mock('$lib/avif-support', async (orig) => ({ ...(await orig<typeof import('$lib/avif-support')>()), checkAvif: async () => browser.avif }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/me/paints') } }));

let decode: (f: File) => Promise<unknown>;
beforeEach(() => {
  decode = async () => ({ width: 128, height: 128, close() {} });
  vi.stubGlobal('createImageBitmap', (f: File) => decode(f));
  URL.createObjectURL = () => 'blob:x';
  URL.revokeObjectURL = () => {};
  HTMLCanvasElement.prototype.getContext = (() => ({ drawImage() {} })) as never;
  HTMLCanvasElement.prototype.toBlob = function (cb: BlobCallback) {
    cb(new Blob(['x'], { type: 'image/png' }));
  };
});

const png = (name: string) => new File(['x'], name, { type: 'image/png' });

describe('paint picture file', { timeout: 30000 }, () => {
  it('forgets the earlier picture when the next file can’t be read', async () => {
    render(PaintStudio, { backend: null });
    await fireEvent.click(await screen.findByRole('radio', { name: 'Animated' }, { timeout: 10000 }));
    await fireEvent.click(await screen.findByRole('radio', { name: /Upload file/ }, { timeout: 10000 }));
    const input = (await screen.findByLabelText(/GIF, PNG, APNG, JPEG, WebP or AVIF/, undefined, { timeout: 10000 })) as HTMLInputElement;
    await fireEvent.change(input, { target: { files: [png('a.png')] } });
    await screen.findByText(/128 × 128 px/);
    decode = async () => {
      throw new Error('bad');
    };
    await fireEvent.change(input, { target: { files: [png('b.png')] } });
    await screen.findAllByText(/Couldn’t read that picture/);
    expect(screen.queryByText(/128 × 128 px/)).toBeNull();
  });
});

describe('AVIF paint picture', { timeout: 30000 }, () => {
  it('is taken as it is, typed from its bytes when the system names no type', async () => {
    render(PaintStudio, { backend: null });
    await fireEvent.click(await screen.findByRole('radio', { name: 'Animated' }, { timeout: 10000 }));
    await fireEvent.click(await screen.findByRole('radio', { name: /Upload file/ }, { timeout: 10000 }));
    const input = (await screen.findByLabelText(/GIF, PNG, APNG, JPEG, WebP or AVIF/, undefined, { timeout: 10000 })) as HTMLInputElement;
    const bytes = new Uint8Array([0, 0, 0, 16, 102, 116, 121, 112, 97, 118, 105, 102, 0, 0, 0, 0]);
    await fireEvent.change(input, { target: { files: [new File([bytes], 'a.avif')] } });
    await screen.findByText(/128 × 128 px/);
    expect(screen.queryByRole('dialog', { name: 'Edit paint picture' })).toBeNull();
    screen.getByRole('button', { name: 'Edit picture' });
  });

  it('says a broken one can’t be read, and keeps no picture', async () => {
    decode = async () => {
      throw new Error('broken');
    };
    render(PaintStudio, { backend: null });
    await fireEvent.click(await screen.findByRole('radio', { name: 'Animated' }, { timeout: 10000 }));
    await fireEvent.click(await screen.findByRole('radio', { name: /Upload file/ }, { timeout: 10000 }));
    const input = (await screen.findByLabelText(/GIF, PNG, APNG, JPEG, WebP or AVIF/, undefined, { timeout: 10000 })) as HTMLInputElement;
    await fireEvent.change(input, { target: { files: [new File(['x'], 'a.avif', { type: 'image/avif' })] } });
    await screen.findAllByText(/Couldn’t read that picture/);
    expect(screen.queryByRole('button', { name: 'Edit picture' })).toBeNull();
  });
});
