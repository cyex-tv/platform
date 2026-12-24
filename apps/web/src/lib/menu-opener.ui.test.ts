// A ⋯ button closes the menu it opened: a second press must not close it and open it again.
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { beforeEach, expect, it, vi } from 'vitest';
import { forgetMe, session } from '$lib/tool/session.svelte';
import BrowseGrid from '$lib/components/browse/BrowseGrid.svelte';
import { EMPTY } from '$lib/components/browse/selection';
import SetActions from '$lib/sets/SetActions.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn(async () => ({})) }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/search') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql, onSignedOut: () => () => {} }));

beforeEach(() => {
  forgetMe();
  session.known = true;
  HTMLElement.prototype.showPopover = function () {};
});

const pic = (id: string, name: string) => ({ id, name, host: '', animated: false, files: [], owner: { id: 'X', displayName: 'kiwi_rae' } });

it('an emote’s menu opens, closes and opens again', async () => {
  const user = userEvent.setup();
  render(BrowseGrid, { items: [pic('E1', 'fernYawn'), pic('E2', 'peaPaws')], label: 'Emotes', selecting: false, sel: EMPTY, onstep: vi.fn(), onstart: vi.fn() });
  const one = screen.getByRole('button', { name: 'More for fernYawn' });
  const two = screen.getByRole('button', { name: 'More for peaPaws' });
  await user.click(one);
  expect(screen.getByRole('menu')).toBeTruthy();
  expect(one.getAttribute('aria-expanded')).toBe('true');
  await user.click(one);
  expect(screen.queryByRole('menu')).toBeNull();
  expect(one.getAttribute('aria-expanded')).toBe('false');
  await user.click(one);
  // Another emote's button moves the menu there.
  await user.click(two);
  expect(screen.getAllByRole('menu')).toHaveLength(1);
  expect(two.getAttribute('aria-expanded')).toBe('true');
  // A press anywhere else still closes it.
  await user.click(document.body);
  expect(screen.queryByRole('menu')).toBeNull();
});

it('a set’s menu closes from its button too', async () => {
  const user = userEvent.setup();
  const { component } = render(SetActions, {});
  const acts = component as unknown as { open: (s: unknown, at: HTMLElement) => void; openFor: (id: string) => boolean };
  const button = document.createElement('button');
  button.setAttribute('aria-haspopup', 'menu');
  button.onclick = async () => {
    acts.open({ id: 'S1', name: 'Main', kind: 'NORMAL', ownerId: 'ME', capacity: 10 }, button);
    await tick();
    button.setAttribute('aria-expanded', String(acts.openFor('S1')));
  };
  document.body.append(button);
  await user.click(button);
  expect(screen.getByTestId('set-menu')).toBeTruthy();
  await user.click(button);
  expect(screen.queryByTestId('set-menu')).toBeNull();
  button.remove();
});
