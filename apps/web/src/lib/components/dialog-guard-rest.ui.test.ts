// The form dialogs that ask "Discard your changes?" before closing with typed input: the delete
// account confirmation, the shop item's gift login (a bare dialog) and the rename in a set.
// Each: type, Escape asks, Keep editing keeps the text, Discard closes; untouched, Escape closes.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';

const { gqlMock } = vi.hoisted(() => ({ gqlMock: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: () => {}, afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/') } }));
vi.mock('$lib/shop/checkout.svelte', () => ({ buy: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: (...a: unknown[]) => gqlMock(...a),
  onSignedOut: () => () => {},
}));

// The first import of a big component is transformed on the spot.
vi.setConfig({ testTimeout: 30_000 });

beforeEach(() => {
  gqlMock.mockReset();
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

/** Press Escape: true when the dialog kept itself open (the question, or busy). */
const esc = (d: Element) => {
  const e = new Event('cancel', { cancelable: true });
  d.dispatchEvent(e);
  return e.defaultPrevented;
};
const isOpen = (d: Element) => d.hasAttribute('open');

async function expectGuard(dialog: HTMLElement, field: HTMLInputElement, typed: string) {
  expect(esc(dialog)).toBe(true);
  expect(isOpen(dialog)).toBe(true);
  await screen.findByText('Discard your changes?');
  // Focus moves to the safe choice.
  await waitFor(() => expect(document.activeElement?.textContent).toBe('Keep editing'));
  await fireEvent.click(screen.getByRole('button', { name: 'Keep editing', hidden: true }));
  expect(screen.queryByText('Discard your changes?')).toBeNull();
  expect(field.value).toBe(typed);
  expect(isOpen(dialog)).toBe(true);
  expect(esc(dialog)).toBe(true);
  await screen.findByText('Discard your changes?');
  await fireEvent.click(screen.getByRole('button', { name: 'Discard', hidden: true }));
  expect(isOpen(dialog)).toBe(false);
}

describe('delete account', () => {
  it('asks once something is typed, and closes at once when untouched', async () => {
    const { session } = await import('$lib/tool/session.svelte');
    session.me = { identities: [{ login: 'lumen_fox' }] } as never;
    const { default: DeleteAccount } = await import('$lib/account/DeleteAccount.svelte');
    render(DeleteAccount);
    const open = () => fireEvent.click(screen.getAllByRole('button', { name: 'Delete account' })[0]);
    await open();
    const dialog = document.querySelector('dialog')!;
    expect(isOpen(dialog)).toBe(true);
    expect(esc(dialog)).toBe(false); // untouched: Escape is left to the browser, which closes it
    dialog.close();
    await open();
    const field = dialog.querySelector('input')!;
    await fireEvent.input(field, { target: { value: 'lumen' } });
    await expectGuard(dialog, field, 'lumen');
  });
});

describe('shop item (a bare dialog)', () => {
  const item = {
    id: '42', name: 'Winter pack', description: null, priceCents: 499, currency: 'EUR', paddlePriceId: null, badges: [], paints: [],
    activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: 0, available: true, owned: false, deleted: false,
  } as unknown as ShopItemFieldsFragment;

  it('the gift login asks, in place of the item footer', async () => {
    const { default: ItemDialog } = await import('$lib/shop/ItemDialog.svelte');
    const onclose = vi.fn();
    render(ItemDialog, { item, gift: true, name: 'lumen_fox', signedIn: true, onclose });
    const dialog = await waitFor(() => {
      const d = document.querySelector('dialog[open]');
      expect(d).toBeTruthy();
      return d as HTMLElement;
    });
    expect(esc(dialog)).toBe(false); // nothing typed: Escape is left to the browser
    const field = dialog.querySelector<HTMLInputElement>('input.ui-input')!;
    await fireEvent.input(field, { target: { value: 'quietoak' } });
    expect(esc(dialog)).toBe(true);
    await screen.findByText('Discard your changes?');
    expect(dialog.className).toContain('asking-bare');
    await waitFor(() => expect(document.activeElement?.textContent).toBe('Keep editing'));
    await fireEvent.click(screen.getByRole('button', { name: 'Keep editing', hidden: true }));
    expect(field.value).toBe('quietoak');
    expect(esc(dialog)).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard', hidden: true }));
    expect(isOpen(dialog)).toBe(false);
    expect(onclose).toHaveBeenCalled();
  });
});

describe('rename in a set', () => {
  const member = (name: string, zeroWidth = false) => ({
    name, zeroWidth, addedAt: '2026-01-01T00:00:00Z',
    emote: { id: 'e1', name: 'wave', host: '//cdn.test/e1', animated: false, processing: 'READY', files: [{ name: '1x.webp', width: 32, height: 32, isStatic: true }], state: 'APPROVED', flags: { zeroWidth: false, animated: false }, owner: null, approvals: null },
  });

  it('asks when the name or zero-width differs from what it opened with', async () => {
    gqlMock.mockResolvedValue({ setEmotes: { total: 1, items: [member('wave')] } });
    const { default: SetEmotes } = await import('$lib/tool/SetEmotes.svelte');
    render(SetEmotes, { setId: 's1', capacity: 100, used: 1, onchange: vi.fn() });
    const open = async () => fireEvent.click(await screen.findByRole('button', { name: /^Rename .?wave.?$/ }));
    await open();
    const dialog = document.querySelector('dialog[open]') as HTMLDialogElement;
    const field = dialog.querySelector<HTMLInputElement>('input.ui-input')!;
    expect(esc(dialog)).toBe(false); // as opened: no question
    dialog.close();
    await open();
    await fireEvent.input(field, { target: { value: 'wave2' } });
    await expectGuard(dialog, field, 'wave2');
    // Typing the name back to what it was is not a change.
    await open();
    await fireEvent.input(field, { target: { value: 'wave2' } });
    await fireEvent.input(field, { target: { value: 'wave' } });
    expect(esc(dialog)).toBe(false);
    dialog.close();
  });

  it('ignores a second remove while the grid settles, and offers Undo', async () => {
    gqlMock.mockImplementation(async (doc: { toString(): string } | unknown, vars?: Record<string, unknown>) => {
      const text = JSON.stringify(doc);
      if (text.includes('RemoveSetEmote')) return { removeSetEmote: true };
      if (text.includes('AddSetEmote')) return { addSetEmote: { name: 'wave' } };
      void vars;
      return { setEmotes: { total: 2, items: [member('wave'), { ...member('hello'), emote: { ...member('hello').emote, id: 'e-hello' } }] } };
    });
    const { default: SetEmotes } = await import('$lib/tool/SetEmotes.svelte');
    const { toasts } = await import('$lib/tool/notices.svelte');
    toasts.length = 0;
    render(SetEmotes, { setId: 's1', capacity: 100, used: 2, onchange: vi.fn() });
    const trash = await screen.findByRole('button', { name: /^Remove .?wave.?$/ });
    await fireEvent.click(trash);
    await fireEvent.click(await screen.findByRole('button', { name: /^Remove .?hello.?$/ }));
    await waitFor(() => expect(toasts.some((t) => t.text.includes('removed') && t.action?.label === 'Undo')).toBe(true));
    expect(gqlMock.mock.calls.filter((c) => JSON.stringify(c[0]).includes('RemoveSetEmote')).length).toBe(1);
  });
});
