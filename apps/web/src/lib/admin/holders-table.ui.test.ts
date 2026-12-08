import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import HoldersTable from './HoldersTable.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})), gqlPublic: vi.fn(async () => ({})) }));

const grant = { kind: 'BADGE', itemId: 'B1', itemName: 'Early', accountId: 'A1', source: 'STAFF', grantedAt: '2026-11-05T12:00:00Z', active: true };

describe('HoldersTable with a search that matches nobody', () => {
  it('offers Clear filters, which brings the holders back', async () => {
    render(HoldersTable, { grants: [grant] as never, itemName: 'Early' });
    const search = screen.getByPlaceholderText('Name or account ID…') as HTMLInputElement;
    await fireEvent.input(search, { target: { value: 'zzzz-nobody' } });
    expect(await screen.findByText('No matching holders.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
    expect(search.value).toBe('');
    expect(screen.queryByText('No matching holders.')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Clear filters' })).toBeNull();
  });
});
