import { describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

import { iso } from '$lib/format';
import { leaves, localDecision, reasonTitle, shrinkQueue, type Card } from './queue-state';

const card = (id: string, o: Record<string, unknown> = {}) =>
  ({ id, name: id, flags: { private: false }, approvals: { publicListing: 'PENDING', personalUse: 'PENDING' }, files: [{ name: '1x.webp', format: 'webp', scale: 1, width: 32, height: 32, size: 1, isStatic: true }], ...o }) as unknown as Card;
const queue = () => ({
  items: [card('a'), card('b', { flags: { private: true } }), card('c')],
  total: 3,
  counts: { pending: 3, public: 2, limited: 1, personal: 3 },
});

describe('leaves', () => {
  it('a listing verdict leaves the main tab, a personal one the personal tab', () => {
    expect(leaves('listing', 'main')).toBe(true);
    expect(leaves('personal', 'main')).toBe(false);
    expect(leaves('personal', 'personal')).toBe(true);
    expect(leaves('listing', 'personal')).toBe(false);
  });
});

describe('localDecision', () => {
  it('Approve both on a too-wide emote denies personal use', () => {
    const wide = card('w', { files: [{ name: '1x.webp', format: 'webp', scale: 1, width: 400, height: 32, size: 1, isStatic: true }] });
    expect(localDecision('both', wide)).toEqual({ listing: 'APPROVE', personal: 'DENY' });
    expect(localDecision('both', card('n'))).toEqual({ listing: 'APPROVE', personal: 'APPROVE' });
  });
});

describe('shrinkQueue', () => {
  it('removes what left the main tab and drops the counts (private ones count as limited)', () => {
    const q = queue();
    const out = shrinkQueue(q, [q.items[0], q.items[1]], 'listing', 'main', false);
    expect(out.items.map((e) => e.id)).toEqual(['c']);
    expect(out.total).toBe(1);
    expect(out.counts).toEqual({ pending: 1, public: 1, limited: 0, personal: 3 });
  });
  it('keeps the upload when the verdict is on the other part, with its new approvals', () => {
    const q = queue();
    const out = shrinkQueue(q, [q.items[0]], 'personal', 'main', false);
    expect(out.items).toHaveLength(3);
    expect((out.items[0] as Card).approvals).toMatchObject({ personalUse: 'APPROVED' });
    expect(out.total).toBe(3);
    expect(out.counts.personal).toBe(2);
  });
  it('leaves the counts alone in Resolved', () => {
    const q = queue();
    expect(shrinkQueue(q, [q.items[0]], 'listing', 'main', true).counts).toEqual(q.counts);
  });
});

describe('reasonTitle', () => {
  it('names the verdict and the upload, or the number of uploads', () => {
    expect(reasonTitle(null)).toBe('Reason');
    expect(reasonTitle({ es: [card('Pog')], action: 'reject' })).toBe(`Reject ${iso('Pog')}`);
    expect(reasonTitle({ es: [card('a'), card('b')], action: 'deny-listing' })).toBe('Deny public listing for 2 uploads');
    expect(reasonTitle({ es: [card('a')], action: 'deny-personal' })).toBe(`Deny personal use for ${iso('a')}`);
  });
});
