import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/environment', () => ({ browser: false, dev: false }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

import { ApiError } from '$lib/api';
import { setNameRules, type NameRules } from '$lib/name-rules.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import EmoteNamesDialog from './EmoteNamesDialog.svelte';
import { emoteNames, openNames, type NamesChange } from './names.svelte';

const opName = (doc: unknown) => String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1];

/** The set as the fake API holds it: name → emote id. */
let held: Map<string, string>;
let capacity = 1000;
let fail: Partial<Record<string, ApiError>>;

function api() {
  gql.mockImplementation(async (doc: unknown, v: Record<string, any>) => {
    const op = opName(doc) ?? '';
    const refused = fail[op];
    if (refused) {
      delete fail[op];
      throw refused;
    }
    switch (op) {
      case 'SetSlots':
        return {
          set: { id: 'S1', capacity, slotsUsed: held.size },
          setEmotes: { total: held.size, items: [...held].map(([name, id]) => ({ name, emote: { id } })) },
        };
      case 'AddSetEmote':
        if (v.input.keepAs) held.set(v.input.keepAs, v.input.replaceEmoteId);
        held.set(v.input.name, v.emoteId);
        return { addSetEmote: { name: v.input.name } };
      case 'UpdateSetEmote':
        held.delete(v.name);
        held.set(v.input.name, v.emoteId);
        return { updateSetEmote: { name: v.input.name, zeroWidth: false } };
      case 'RemoveSetEmote':
        held.delete(v.name);
        return { removeSetEmote: true };
      default:
        throw new Error(`unexpected ${op}`);
    }
  });
}

function open(start?: string) {
  const onchange = vi.fn<(c: NamesChange) => void>();
  render(EmoteNamesDialog);
  openNames({ set: { id: 'S1', label: 'Main' }, emote: { id: 'E', name: 'catJAM', owner: 'nora' }, start, onchange });
  return onchange;
}

const addField = () => screen.getByRole('textbox', { name: /^Add/ }) as HTMLInputElement;
const row = (name: string) => screen.getByRole('textbox', { name: `Name ${name}` }) as HTMLInputElement;

beforeEach(() => {
  capacity = 1000;
  emoteNames.request = null;
  held = new Map([['pog', 'OTHER']]);
  fail = {};
  gql.mockReset();
  api();
  toasts.splice(0);
  setNameRules({ scripts: [], symbols: '', updatedAt: null, updatedBy: null } as unknown as NameRules);
});
afterEach(() => {
  emoteNames.request = null;
});

describe('Names in a set', () => {
  it('replaces one slot in a full set without touching other aliases', async () => {
    capacity = 2;
    held.set('otherName', 'OTHER');
    const changed = open('pog');
    const replace = await screen.findByRole('button', { name: 'Replace' });
    expect(screen.queryByText('Rename existing')).toBeNull();
    await fireEvent.click(replace);
    await waitFor(() => expect(changed).toHaveBeenCalledTimes(2));
    expect(changed.mock.calls[0][0]).toEqual({ kind: 'remove', id: 'OTHER', name: 'pog', stillIn: true });
    expect(held.get('otherName')).toBe('OTHER');
    expect(held.get('pog')).toBe('E');
    expect(gql).toHaveBeenCalledWith(expect.anything(), { setId: 'S1', emoteId: 'E', input: { name: 'pog', replaceEmoteId: 'OTHER', keepAs: null } });
  });

  it('renames the previous emote and adds in a single request', async () => {
    const changed = open('pog');
    await fireEvent.click(await screen.findByText('Rename existing'));
    const field = screen.getByLabelText('Keep the existing emote as');
    await fireEvent.input(field, { target: { value: 'pog' } });
    expect((screen.getByText('Keep both') as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.input(field, { target: { value: 'oldPog' } });
    await fireEvent.click(screen.getByText('Keep both'));
    await waitFor(() => expect(held.get('oldPog')).toBe('OTHER'));
    expect(held.get('pog')).toBe('E');
    expect(changed.mock.calls[0][0]).toEqual({ kind: 'rename', id: 'OTHER', from: 'pog', to: 'oldPog' });
  });

  it('keeps the existing name when the incoming emote is renamed', async () => {
    open('pog');
    await fireEvent.click(await screen.findByText('Rename new'));
    await tick();
    expect(document.activeElement).toBe(addField());
    await fireEvent.input(addField(), { target: { value: 'newPog' } });
    await fireEvent.click(screen.getByText('Add'));
    await waitFor(() => expect(held.get('newPog')).toBe('E'));
    expect(held.get('pog')).toBe('OTHER');
  });

  it('refreshes on a stale replacement without retrying the write', async () => {
    const changed = open('pog');
    const replace = await screen.findByText('Replace');
    held.delete('pog');
    fail.AddSetEmote = new ApiError('That name changed.', 'slot_changed');
    await fireEvent.click(replace);
    expect(await screen.findByText('That name changed.')).toBeTruthy();
    expect(screen.queryByText('Replace')).toBeNull();
    expect(changed).not.toHaveBeenCalled();
  });

  it('starts from the emote’s own name when it isn’t in the set yet', async () => {
    const onchange = open();
    expect(await screen.findByText('Not in this set yet.')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Names in Main' })).toBeTruthy();
    expect(screen.getByText('1 / 1.000')).toBeTruthy();
    await waitFor(() => expect(addField().value).toBe('catJAM'));
    await fireEvent.click(screen.getByRole('button', { name: 'Add to Main' }));
    await waitFor(() => expect(onchange).toHaveBeenCalledWith({ kind: 'add', id: 'E', name: 'catJAM' }));
    expect(row('catJAM')).toBeTruthy();
    expect(screen.getByText('Original name')).toBeTruthy();
    expect(screen.getByText('2 / 1.000')).toBeTruthy();
    // The dialog stays open for more names.
    expect(emoteNames.request).not.toBeNull();
  });

  it('adds a second name with Enter', async () => {
    held.set('catJAM', 'E');
    const onchange = open();
    await waitFor(() => expect(row('catJAM')).toBeTruthy());
    await fireEvent.input(addField(), { target: { value: 'vibe' } });
    await fireEvent.keyDown(addField(), { key: 'Enter' });
    await waitFor(() => expect(row('vibe')).toBeTruthy());
    expect(onchange).toHaveBeenCalledWith({ kind: 'add', id: 'E', name: 'vibe' });
    expect(addField().value).toBe('');
    expect(screen.getByRole('button', { name: 'Add' })).toBeTruthy();
  });

  it('renames a row: Save shows once the text changed, Escape puts it back', async () => {
    held.set('catJAM', 'E');
    held.set('vibe', 'E');
    const onchange = open();
    await waitFor(() => expect(row('vibe')).toBeTruthy());
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    await fireEvent.input(row('vibe'), { target: { value: 'vibing' } });
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
    await fireEvent.keyDown(row('vibe'), { key: 'Escape' });
    expect(row('vibe').value).toBe('vibe');
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    await fireEvent.input(row('vibe'), { target: { value: 'vibing' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(onchange).toHaveBeenCalledWith({ kind: 'rename', id: 'E', from: 'vibe', to: 'vibing' }));
    expect(row('vibing').value).toBe('vibing');
  });

  it('removes a row and puts it back with Undo', async () => {
    held.set('catJAM', 'E');
    held.set('vibe', 'E');
    const onchange = open();
    await waitFor(() => expect(row('vibe')).toBeTruthy());
    await fireEvent.click(screen.getByRole('button', { name: 'Remove vibe' }));
    await waitFor(() => expect(screen.queryByRole('textbox', { name: 'Name vibe' })).toBeNull());
    expect(onchange).toHaveBeenCalledWith({ kind: 'remove', id: 'E', name: 'vibe', stillIn: true });
    const toast = toasts.find((t) => t.action?.label === 'Undo');
    expect(toast?.text).toBe('Removed vibe from Main.');
    // The toast sits behind the open dialog, so the dialog offers Undo too.
    await fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(row('vibe')).toBeTruthy());
    expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull();
    expect(onchange).toHaveBeenLastCalledWith({ kind: 'add', id: 'E', name: 'vibe' });
    expect(held.get('vibe')).toBe('E');
  });

  it('checks names as you type: taken, a switched-off script, emoji', async () => {
    held.set('catJAM', 'E');
    held.set('vibe', 'E');
    setNameRules({ scripts: [{ id: 'cyrillic', name: 'Cyrillic', sample: 'Ж', enabled: false }], symbols: '', updatedAt: null, updatedBy: null } as unknown as NameRules);
    open();
    await waitFor(() => expect(row('vibe')).toBeTruthy());
    await fireEvent.input(addField(), { target: { value: 'pog' } });
    expect(screen.getByText('Another emote in this set is already called pog.')).toBeTruthy();
    await fireEvent.input(addField(), { target: { value: 'catJAM' } });
    expect(screen.getByText('This emote is already in the set as catJAM.')).toBeTruthy();
    await fireEvent.input(addField(), { target: { value: 'Привет' } });
    expect(screen.getByText('Names in Cyrillic are switched off for now.')).toBeTruthy();
    await fireEvent.input(addField(), { target: { value: 'cat😀' } });
    expect(screen.getByText("Names can use letters, digits and _ - . : ; ! ? ' ( ) < > = + * & # ^ ~.")).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Add' }) as HTMLButtonElement).disabled).toBe(true);
    // A row renamed onto another name of the same emote.
    await fireEvent.input(row('vibe'), { target: { value: 'catJAM' } });
    const item = row('vibe').closest('li') as HTMLElement;
    expect(within(item).getByText('This emote is already in the set as catJAM.')).toBeTruthy();
    expect(within(item).queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('says the API’s refusals under the field', async () => {
    held.set('catJAM', 'E');
    open();
    await waitFor(() => expect(row('catJAM')).toBeTruthy());
    fail.AddSetEmote = new ApiError('Another emote in this set has that name.', 'name_taken');
    await fireEvent.input(addField(), { target: { value: 'fresh' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add' }));
    expect(await screen.findByText('Another emote in this set is already called fresh.')).toBeTruthy();
    fail.AddSetEmote = new ApiError('This set is full.', 'set_full');
    await fireEvent.input(addField(), { target: { value: 'fresh2' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add' }));
    expect(await screen.findByText('This set is full. Remove an emote first.')).toBeTruthy();
    fail.AddSetEmote = new ApiError('Names in Thai are switched off for now.', 'name_script_off');
    await fireEvent.input(addField(), { target: { value: 'fresh3' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add' }));
    expect(await screen.findByText('Names in Thai are switched off for now.')).toBeTruthy();
    fail.UpdateSetEmote = new ApiError('Another emote in this set has that name.', 'name_taken');
    await fireEvent.input(row('catJAM'), { target: { value: 'other' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Another emote in this set is already called other.')).toBeTruthy();
  });

  describe('a set with many pages', () => {
    /** Answers `SetSlots` by page, a moment later each, and notes what was asked. */
    function paged(total: number, broken: (page: number, tries: number) => boolean = () => false) {
      const seen = { asked: [] as number[], most: 0, now: 0 };
      gql.mockImplementation(async (_doc: unknown, v: { page: number; perPage: number }) => {
        seen.asked.push(v.page);
        seen.most = Math.max(seen.most, ++seen.now);
        await new Promise((r) => setTimeout(r, 5));
        seen.now--;
        if (broken(v.page, seen.asked.filter((p) => p === v.page).length)) throw new ApiError('Couldn’t reach cyex.tv.', 'network');
        const from = (v.page - 1) * v.perPage;
        const items = Array.from({ length: Math.min(v.perPage, total - from) }, (_, i) => ({ name: `n${from + i}`, emote: { id: from + i === total - 1 ? 'E' : 'OTHER' } }));
        return { set: { id: 'S1', capacity: 10000, slotsUsed: total }, setEmotes: { total, items } };
      });
      return seen;
    }
    const pages = Array.from({ length: 12 }, (_, i) => i + 1);

    it('reads at most four pages at a time, in order, and asks a failed one once more', async () => {
      const seen = paged(2400, (page, tries) => page === 5 && tries === 1);
      open();
      await waitFor(() => expect(row('n2399')).toBeTruthy(), { timeout: 4000 });
      expect(seen.most).toBe(4);
      expect([...new Set(seen.asked)]).toEqual(pages);
      expect(seen.asked.filter((p) => p === 5)).toHaveLength(2);
      expect(seen.asked).toHaveLength(13);
    });

    it('gives up when a page fails twice, and asks for no more', async () => {
      const seen = paged(10000, (page) => page === 2);
      open();
      expect(await screen.findByText('Couldn’t reach cyex.tv.', undefined, { timeout: 4000 })).toBeTruthy();
      const asked = seen.asked.length;
      await new Promise((r) => setTimeout(r, 50));
      expect(seen.asked).toHaveLength(asked);
      expect(seen.asked.filter((p) => p === 2)).toHaveLength(2);
    });

    it('stops reading once the dialog closes', async () => {
      const seen = paged(10000);
      open();
      await waitFor(() => expect(seen.asked.length).toBeGreaterThan(4));
      emoteNames.request = null;
      await tick();
      await new Promise((r) => setTimeout(r, 20));
      const asked = seen.asked.length;
      await new Promise((r) => setTimeout(r, 50));
      expect(seen.asked).toHaveLength(asked);
      expect(asked).toBeLessThan(50);
    });
  });

  it('fills the add field with the clashing name from a quick add', async () => {
    held.set('catJAM', 'OTHER');
    open('catJAM');
    expect(await screen.findByRole('heading', { name: 'catJAM is taken in Main' })).toBeTruthy();
    await fireEvent.click(screen.getByText('Rename new'));
    await tick();
    expect(addField().value).toBe('catJAM');
    expect(screen.getByText('Another emote in this set is already called catJAM.')).toBeTruthy();
  });
});
