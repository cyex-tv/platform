import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import EntitlementTree from './EntitlementTree.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const grant = (o: Record<string, unknown>) => ({
  kind: 'BADGE', itemId: 'B1', itemName: 'Early', accountId: 'A', source: 'STAFF', grantedAt: '2026-11-05T12:00:00Z', active: true, ...o,
});

describe('EntitlementTree list', () => {
  it('marks the open row with aria-current, not aria-selected (it is a plain table)', () => {
    const grants = [grant({}), grant({ itemId: 'B2', itemName: 'Late' })] as never;
    render(EntitlementTree, { grants, root: 'Someone', view: 'list', picked: 1 });
    const rows = screen.getAllByRole('row').filter((r) => r.hasAttribute('data-row'));
    expect(rows.map((r) => r.getAttribute('aria-current'))).toEqual([null, 'true']);
    expect(rows.some((r) => r.hasAttribute('aria-selected'))).toBe(false);
  });
});
