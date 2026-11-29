import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import ActionPicker from './ActionPicker.svelte';

const options = ['role.assigned', 'emote.taken_down', 'cosmetic.granted'];

describe('ActionPicker', () => {
  it('stays open while several actions are picked, and shows them compactly', async () => {
    const user = userEvent.setup();
    const onchange = vi.fn();
    const { rerender } = render(ActionPicker, { options, value: [], onchange });
    await user.click(screen.getByRole('button', { name: 'Actions: any' }));
    await screen.findByRole('dialog', { name: 'Actions' });

    await user.click(screen.getByRole('checkbox', { name: /Role assigned/ }));
    expect(onchange).toHaveBeenLastCalledWith(['role.assigned']);
    expect(screen.queryByRole('dialog')).not.toBeNull();

    await rerender({ options, value: ['role.assigned'], onchange });
    await user.click(screen.getByRole('checkbox', { name: /Emote taken down/ }));
    expect(onchange).toHaveBeenLastCalledWith(['role.assigned', 'emote.taken_down']);
    expect(screen.queryByRole('dialog')).not.toBeNull();

    await rerender({ options, value: ['role.assigned', 'emote.taken_down', 'cosmetic.granted'], onchange });
    expect(screen.getByRole('button', { name: 'Actions: Role assigned +2' })).toBeTruthy();

    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('closes on a click outside', async () => {
    const user = userEvent.setup();
    render(ActionPicker, { options, value: [], onchange: vi.fn() });
    await user.click(screen.getByRole('button', { name: 'Actions: any' }));
    await screen.findByRole('dialog');
    await user.click(document.body);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('finds an option by its words or its raw name', async () => {
    const user = userEvent.setup();
    render(ActionPicker, { options, value: [], onchange: vi.fn() });
    await user.click(screen.getByRole('button', { name: 'Actions: any' }));
    const find = await screen.findByRole('textbox', { name: 'Find an action' });
    await user.type(find, 'taken');
    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    await user.clear(find);
    await user.type(find, 'cosmetic.gr');
    expect(screen.getByRole('checkbox', { name: /Cosmetic granted/ })).toBeTruthy();
    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
  });
});
