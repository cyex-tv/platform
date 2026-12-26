// The last verdict and its Undo: shown in the queue's bars, never as a toast over the buttons.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
import { toasts } from '$lib/tool/notices.svelte';
import type { Card } from './queue-state';
import LastVerdict from './LastVerdict.svelte';
import { createVerdicts, UNDO_MS } from './verdicts.svelte';

const card = (id: string, name: string) => ({ id, name, flags: { private: false } }) as unknown as Card;
function queue() {
  let data = { items: [card('1', 'pupHmm'), card('2', 'longBoi')], total: 2, counts: { pending: 2, public: 0, limited: 0, personal: 0 } };
  return createVerdicts<typeof data>({ mode: () => 'main', resolved: () => false, data: () => data, set: (d) => (data = d), reload: () => {}, leave: () => {}, onbatch: () => {}, restored: () => {} });
}
vi.mock('svelte', async (orig) => ({ ...(await orig<typeof import('svelte')>()), onDestroy: () => {} }));

beforeEach(() => { vi.useFakeTimers(); gql.mockReset(); gql.mockResolvedValue({}); toasts.length = 0; });
afterEach(() => { vi.useRealTimers(); });

describe('the last verdict', () => {
  it('is kept in the bar, with no toast', async () => {
    const q = queue();
    q.decide([card('1', 'pupHmm')], 'listing');
    flushSync();
    expect(q.last?.text).toContain('approved');
    expect(q.next?.id).toBe(q.last?.id);
    expect(toasts).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(UNDO_MS + 10);
    expect(q.next).toBeNull();
    expect(q.last?.text).toContain('approved');
  });

  it('says what was taken back, and Undo then takes the one before', () => {
    const q = queue();
    q.decide([card('1', 'pupHmm')], 'listing');
    q.decide([card('2', 'longBoi')], 'both');
    q.undoLatest();
    flushSync();
    expect(q.last).toMatchObject({ tone: 'back' });
    expect(q.last?.text).toContain('longBoi');
    expect(q.waiting.size).toBe(1);
    expect(q.next?.text).toContain('pupHmm');
    expect(toasts).toHaveLength(0);
  });

  it('keeps its Undo button when there is nothing to take back', async () => {
    const onundo = vi.fn();
    const { rerender } = render(LastVerdict, { last: null, next: null, undoable: 0, onundo });
    const b = screen.getByRole('button', { name: 'Undo last verdict' }) as HTMLButtonElement;
    expect(b.disabled).toBe(true);
    const last = { id: 1, text: 'pupHmm approved', tone: 'ok' as const, at: 0 };
    await rerender({ last, next: last, undoable: 1, onundo });
    expect(screen.getByRole('status').textContent).toContain('pupHmm approved');
    await fireEvent.click(b);
    expect(onundo).toHaveBeenCalledOnce();
  });
});
