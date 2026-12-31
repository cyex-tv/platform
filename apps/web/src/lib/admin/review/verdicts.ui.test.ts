// The last verdict and its Undo: shown in the queue's bars, never as a toast over the buttons.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
import { ApiError } from '$lib/api';
import { toasts } from '$lib/tool/notices.svelte';
import type { Card } from './queue-state';
import LastVerdict from './LastVerdict.svelte';
import { createVerdicts, UNDO_MS } from './verdicts.svelte';

const card = (id: string, name: string, tags: string[] = []) => ({ id, name, tags, flags: { private: false } }) as unknown as Card;
const reload = vi.fn();
const reread = vi.fn();
function queue() {
  let data = { items: [card('1', 'pupHmm'), card('2', 'longBoi')], total: 2, counts: { pending: 2, public: 0, limited: 0, personal: 0 } };
  return createVerdicts<typeof data>({ mode: () => 'main', resolved: () => false, data: () => data, set: (d) => (data = d), reload, reread, leave: () => {}, onbatch: () => {}, restored: () => {} });
}
vi.mock('svelte', async (orig) => ({ ...(await orig<typeof import('svelte')>()), onDestroy: () => {} }));

beforeEach(() => { vi.useFakeTimers(); gql.mockReset(); gql.mockResolvedValue({}); toasts.length = 0; reload.mockReset(); reread.mockReset(); });
afterEach(() => { vi.useRealTimers(); });

describe('a verdict on what was on screen', () => {
  const sent = async (es: Card[], action: Parameters<ReturnType<typeof queue>['decide']>[1], answer: unknown = {}, reason?: string) => {
    gql.mockReset().mockResolvedValue(answer);
    const q = queue();
    q.decide(es, action, reason);
    await vi.advanceTimersByTimeAsync(UNDO_MS + 10);
    return gql.mock.calls[0][1];
  };
  const one = [card('1', 'pupHmm', ['dog', 'cute'])];
  const two = [...one, card('2', 'longBoi')];
  const seen = [{ id: '1', name: 'pupHmm', tags: ['dog', 'cute'] }, { id: '2', name: 'longBoi', tags: [] }];

  it('says the name and the tags with every kind of call', async () => {
    expect(await sent(one, 'listing')).toEqual({ id: '1', seenName: 'pupHmm', seenTags: ['dog', 'cute'] });
    const none = { done: ['1', '2'], failed: [] };
    expect(await sent(two, 'listing', { reviewEmotes: none })).toMatchObject({ ids: ['1', '2'], verdict: 'APPROVE', seen });
    expect(await sent(two, 'delete', { reviewEmotes: none }, 'Hate')).toMatchObject({ ids: ['1', '2'], verdict: 'DELETE', reason: 'Hate', seen });
    expect(await sent(one, 'delete', { reviewEmotes: { done: ['1'], failed: [] } })).toMatchObject({ ids: ['1'], verdict: 'DELETE', seen: [seen[0]] });
    expect(await sent(one, 'deny-listing', { reviewApprovals: { done: ['1'], failed: [] } }, 'Blurry')).toMatchObject({ ids: ['1'], input: { publicListing: 'DENY', reason: 'Blurry' }, seen: [seen[0]] });
    expect(await sent(two, 'both', { reviewApprovals: none })).toMatchObject({ ids: ['1', '2'], seen });
    expect(await sent(one, 'personal', { reviewApprovals: { done: ['1'], failed: [] } })).toMatchObject({ seen: [seen[0]] });
  });

  it('is refused for an upload that changed meanwhile, which can be read again on its own', async () => {
    const renamed = 'This emote was renamed since you opened it. Reload it to see its new name.';
    const retagged = "This emote's tags changed since you opened it. Reload it to see them.";
    const refusals = [
      ['listing', renamed, () => gql.mockRejectedValue(new ApiError(renamed, 'not_pending'))],
      ['listing', retagged, () => gql.mockRejectedValue(new ApiError(retagged, 'not_pending'))],
      ['both', renamed, () => gql.mockResolvedValue({ reviewApprovals: { done: [], failed: [{ id: '1', code: 'not_pending', message: renamed }] } })],
    ] as const;
    for (const [action, why, refuse] of refusals) {
      toasts.length = 0;
      reread.mockReset();
      gql.mockReset();
      refuse();
      const q = queue();
      q.decide(one, action);
      await vi.advanceTimersByTimeAsync(UNDO_MS + 10);
      expect(toasts).toHaveLength(1);
      expect(toasts[0].error).toBe(true);
      expect(toasts[0].text).toContain('pupHmm');
      expect(toasts[0].text).toContain(why);
      expect(q.waiting.size).toBe(0);
      expect(reload).not.toHaveBeenCalled();
      expect(toasts[0].action?.label).toBe('Reload it');
      toasts[0].action!.run!();
      expect(reread).toHaveBeenCalledWith('1');
    }
  });

  it('that came after another moderator’s reads the queue again', async () => {
    gql.mockReset().mockRejectedValue(new ApiError('Only pending emotes can be approved or rejected.', 'not_pending'));
    const q = queue();
    q.decide(one, 'listing');
    await vi.advanceTimersByTimeAsync(UNDO_MS + 10);
    expect(toasts.map((t) => [t.error, !!t.action])).toEqual([[true, false]]);
    expect(reload).toHaveBeenCalledOnce();
    expect(reread).not.toHaveBeenCalled();
  });
});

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
