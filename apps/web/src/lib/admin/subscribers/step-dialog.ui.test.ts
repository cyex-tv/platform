// The new-step dialog: its top is pinned (a validation line or the Schedule row grows it
// downwards, it never re-centres), its choices are the 40px size of the fields beside them, and
// the staff note stops at the 200 characters its message says.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import StepDialog from './StepDialog.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(), onSignedOut: () => () => {} }));

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); };
});

describe('step dialog', () => {
  it('has the pinned-top class and 200-character note', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    const dialog = document.querySelector('dialog')!;
    expect(dialog.classList.contains('step-dialog')).toBe(true);
    const note = dialog.querySelector<HTMLInputElement>('.ui-field input')!;
    expect(note.maxLength).toBe(200);
  });

  it('uses the medium segmented size and a full-height Pick button', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    const dialog = document.querySelector('dialog')!;
    expect(dialog.querySelectorAll('.seg.m').length).toBe(2);
    expect(dialog.querySelector('.seg.s')).toBeNull();
    const pick = screen.getByRole('button', { name: /Pick cosmetics/ });
    expect(pick.classList.contains('small')).toBe(false);
    await fireEvent.click(screen.getByRole('radio', { name: 'Schedule' }));
    expect(screen.getByLabelText('Launch date and time')).toBeTruthy();
  });
});
