// The form dialogs that ask "Discard your changes?" before closing with typed input: the delete
// account confirmation, the shop item's gift (who gets it) and the rename in a set.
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

describe('gift a shop item', () => {
  const item = {
    id: '42', name: 'Winter pack', description: null, priceCents: 499, currency: 'EUR', paddlePriceId: null, badges: [], paints: [],
    activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: 0, available: true, owned: false, deleted: false,
  } as unknown as ShopItemFieldsFragment;

  it('asks once a name is typed in the search, and closes at once when untouched', async () => {
    gqlMock.mockResolvedValue({ quickSearch: { users: [], emotes: [] } });
    const { default: GiftItemDialog } = await import('$lib/shop/GiftItemDialog.svelte');
    const { giftFor, openGift } = await import('$lib/shop/gift-item.svelte');
    render(GiftItemDialog, { meId: 'me' });
    openGift(item);
    const dialog = await waitFor(() => {
      const d = document.querySelector('dialog[open]');
      expect(d).toBeTruthy();
      return d as HTMLElement;
    });
    expect(esc(dialog)).toBe(false); // nothing typed: Escape is left to the browser
    const field = dialog.querySelector<HTMLInputElement>('[role="combobox"]')!;
    await fireEvent.input(field, { target: { value: 'quietoak' } });
    await expectGuard(dialog, field, 'quietoak');
    expect(giftFor.item).toBeNull();
  });
});
