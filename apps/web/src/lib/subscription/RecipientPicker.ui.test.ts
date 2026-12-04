import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), fetchWith: (signal: AbortSignal) => ({ signal }) }));

import RecipientPicker from './RecipientPicker.svelte';

const person = (id: string, login: string, name = login) => ({ account: { id, displayName: name, avatar: null }, identities: [{ login, platform: 'TWITCH' }] });
const people = [person('me', 'me', 'Me'), person('u2', 'quietoak', 'quietoak'), person('u3', 'quietfox', 'quietfox')];

beforeEach(() => {
  gql.mockReset().mockResolvedValue({ quickSearch: { emotes: [], users: people } });
});
afterEach(() => cleanup());

async function typed(text: string, props: Record<string, unknown> = {}) {
  const user = userEvent.setup();
  const r = render(RecipientPicker, { props: { value: null, meId: 'me', ...props } });
  const box = screen.getByRole('combobox');
  await user.type(box, text);
  await screen.findAllByRole('option');
  return { user, box, r };
}

describe('the recipient picker', () => {
  it('lists the people the header search finds, with your own row disabled', async () => {
    await typed('qu');
    const rows = screen.getAllByRole('option');
    expect(rows).toHaveLength(3);
    expect(rows[0].getAttribute('aria-disabled')).toBe('true');
    expect(rows[0].textContent).toContain('That’s you');
    expect(rows[1].getAttribute('aria-disabled')).toBeNull();
  });

  it('skips your own row with the arrows, and Enter picks the active one', async () => {
    const { user, box } = await typed('qu');
    await user.keyboard('{ArrowDown}');
    const active = box.getAttribute('aria-activedescendant');
    expect(active).toBeTruthy();
    expect(document.getElementById(active!)?.textContent).toContain('quietoak');
    await user.keyboard('{Enter}');
    expect(screen.getByRole('group').textContent).toContain('quietoak');
    expect(screen.getByRole('button', { name: 'Change' })).toBeTruthy();
  });

  it('does not pick yourself on click', async () => {
    const { user } = await typed('me');
    await user.click(screen.getAllByRole('option')[0]);
    expect(screen.queryByRole('group')).toBeNull();
    expect(screen.getByRole('combobox')).toBeTruthy();
  });

  it('says so when no one is found', async () => {
    gql.mockResolvedValue({ quickSearch: { emotes: [], users: [] } });
    const user = userEvent.setup();
    render(RecipientPicker, { props: { value: null, meId: 'me' } });
    await user.type(screen.getByRole('combobox'), 'zzzz');
    expect(await screen.findByText(/No one found for/)).toBeTruthy();
    expect(screen.queryAllByRole('option')).toHaveLength(0);
  });

  it('Escape closes the list and nothing else', async () => {
    const { user } = await typed('qu');
    const outer = vi.fn();
    document.addEventListener('keydown', outer);
    await user.keyboard('{Escape}');
    document.removeEventListener('keydown', outer);
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(outer).not.toHaveBeenCalled();
  });

  it('Change goes back to searching', async () => {
    const { user } = await typed('qu');
    await user.keyboard('{ArrowDown}{Enter}');
    await user.click(screen.getByRole('button', { name: 'Change' }));
    expect(screen.getByRole('combobox')).toBeTruthy();
  });

  it('Enter on a row moves focus to Change; Change moves it back to the field', async () => {
    const { user } = await typed('qu');
    await user.keyboard('{ArrowDown}{Enter}');
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Change' })));
    await user.keyboard('{Enter}');
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('combobox')));
  });

  it('a click on a row moves focus to Change as well', async () => {
    await typed('qu');
    await userEvent.setup().click(screen.getAllByRole('option')[1]);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Change' })));
  });

  it('the list is a popup over what follows, not part of the flow', async () => {
    await typed('qu');
    const list = screen.getByRole('listbox');
    // The field and its popup share one anchor; the popup is positioned out of the flow.
    expect(list.parentElement?.classList.contains('anchor')).toBe(true);
    expect(list.parentElement?.querySelector('input')).toBeTruthy();
  });

  it('the first Escape closes the list; the next one is handed on to the dialog', async () => {
    const onescape = vi.fn();
    const { user } = await typed('qu', { onescape });
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(onescape).not.toHaveBeenCalled();
    await user.keyboard('{Escape}');
    expect(onescape).toHaveBeenCalledTimes(1);
  });

  it('shows an error under the field', async () => {
    render(RecipientPicker, { props: { value: null, meId: 'me', error: 'Pick who gets the gift.' } });
    expect(screen.getByRole('alert').textContent).toBe('Pick who gets the gift.');
  });

  it('only asks after the last key, and asks again for a new word', async () => {
    const user = userEvent.setup();
    render(RecipientPicker, { props: { value: null, meId: 'me' } });
    await user.type(screen.getByRole('combobox'), 'qui');
    await screen.findAllByRole('option');
    expect(gql).toHaveBeenCalledTimes(1);
    await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'quiet' } });
    await waitFor(() => expect(gql).toHaveBeenCalledTimes(2));
  });
});
