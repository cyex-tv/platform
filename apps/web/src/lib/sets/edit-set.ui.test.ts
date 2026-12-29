// "Edit" on a set's page: name, capacity and tags in one dialog, sent as one request (ADR 0107).
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

import EditSetDialog from './EditSetDialog.svelte';

const SET = { id: 'S1', name: 'Main', kind: 'CHANNEL', capacity: 500, capacityOverride: null, used: 3, tags: ['cats'] };
const RANGE = { min: 3, max: 1200, ownerMax: 1200, used: 3, staff: false };
const updates = () => gql.mock.calls.filter((c) => String(c[0]).includes('mutation UpdateSet')).map((c) => c[1]);

async function setup(props: Record<string, unknown> = {}) {
  const onsaved = vi.fn();
  const r = render(EditSetDialog, { set: SET, canName: true, canTags: true, range: RANGE, onsaved, ...props } as never);
  (r.component as unknown as { open: () => void }).open();
  await tick();
  return { onsaved, user: userEvent.setup() };
}

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => (String(doc).includes('mutation UpdateSet') ? { updateSet: { ...SET, name: 'Winter' } } : {}));
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

describe('the edit set dialog', () => {
  it('saves only what changed, in one request', async () => {
    const { user, onsaved } = await setup();
    const name = screen.getByLabelText('Name');
    await user.clear(name);
    await user.type(name, 'Winter');
    const slots = screen.getByLabelText('Capacity');
    await user.clear(slots);
    await user.type(slots, '1200');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(onsaved).toHaveBeenCalled());
    expect(updates()).toEqual([{ id: 'S1', input: { name: 'Winter', capacity: 1200 } }]);
  });

  it('refuses a capacity past the limit, or below what the set holds', async () => {
    const { user } = await setup();
    const slots = screen.getByLabelText('Capacity');
    await user.clear(slots);
    await user.type(slots, '1201');
    expect(screen.getByText('Must be 1.200 or fewer.')).toBeTruthy();
    await user.clear(slots);
    await user.type(slots, '2');
    expect(screen.getByText(/This set has 3 emotes/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(updates()).toEqual([]);
  });

  it('leaves out the name and the slots of a personal set', async () => {
    await setup({ set: { ...SET, kind: 'PERSONAL', name: 'Personal' }, canName: false, range: null });
    expect(screen.queryByLabelText('Name')).toBeNull();
    expect(screen.queryByLabelText('Capacity')).toBeNull();
  });
});
