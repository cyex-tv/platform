// The import run: a second start while one is in flight does nothing.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { importFlow, startRun, timing } from './import.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const op = (doc: unknown) => /(query|mutation) (\w+)/.exec(String(doc))?.[2] ?? '';
const done = { id: 'J', provider: 'FFZ', state: 'DONE', total: 1, done: 1, imported: 1, skipped: 0, failed: 0, error: null, createdAt: '', finishedAt: null, items: [] };

beforeEach(() => {
  importFlow.parts = [];
  importFlow.running = false;
  timing.wait = () => Promise.resolve();
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    if (op(doc) === 'StartImport') return { startImport: done };
    throw new Error(`not in this test: ${op(doc)}`);
  });
});

describe('startRun', () => {
  it('ignores a second start while the first is running', async () => {
    const list = [{ provider: 'FFZ' as const, name: 'FFZ', ids: ['a'] }];
    const first = startRun(list);
    const second = startRun(list);
    await Promise.all([first, second]);
    expect(gql.mock.calls.filter((c) => op(c[0]) === 'StartImport')).toHaveLength(1);
    expect(importFlow.parts.every((p) => p.state === 'done')).toBe(true);
  });
});
