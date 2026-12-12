import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/environment', () => ({ browser: false, dev: false }));

import { ApiError } from '$lib/api';
import AddAsDialog from './AddAsDialog.svelte';
import { addAs, openAddAs } from './add-as.svelte';

const field = () => screen.getByRole('textbox', { name: /^Name in this set/ }) as HTMLInputElement;
const add = () => screen.getByRole('button', { name: 'Add' });

beforeEach(() => {
  addAs.request = null;
});

describe('Add as…', () => {
  it('starts from the emote’s name and checks a new one as the API does', async () => {
    render(AddAsDialog);
    openAddAs({ setId: 's', setLabel: 'Main', emote: { id: 'e', name: 'catJAM' }, names: new Set(['catJAM', 'pog']), send: vi.fn() });
    await tick();
    await vi.waitFor(() => expect(field().value).toBe('catJAM'));
    await fireEvent.input(field(), { target: { value: 'cat jam' } });
    expect(await screen.findByText("Names can use letters, digits and _ - . : ; ! ? ' ( ) < > = + * & # ^ ~.")).toBeTruthy();
    await fireEvent.input(field(), { target: { value: 'pog' } });
    expect(await screen.findByText('This set already has an emote called pog.')).toBeTruthy();
  });

  it('adds under the name typed, and says a clash the API found under the field', async () => {
    const onadded = vi.fn();
    const send = vi.fn().mockRejectedValueOnce(new ApiError('taken', 'name_taken')).mockResolvedValueOnce(undefined);
    render(AddAsDialog);
    openAddAs({ setId: 's', setLabel: 'Main', emote: { id: 'e', name: 'catJAM' }, send, onadded });
    await tick();
    await vi.waitFor(() => expect(field().value).toBe('catJAM'));
    await fireEvent.input(field(), { target: { value: 'vibe' } });
    await fireEvent.click(add());
    expect(await screen.findByText('Another emote in this set is already called vibe.')).toBeTruthy();
    expect(addAs.request).not.toBeNull();
    await fireEvent.input(field(), { target: { value: 'vibe2' } });
    await fireEvent.click(add());
    await vi.waitFor(() => expect(onadded).toHaveBeenCalledWith('vibe2'));
    expect(send).toHaveBeenLastCalledWith('vibe2');
    expect(addAs.request).toBeNull();
  });
});
