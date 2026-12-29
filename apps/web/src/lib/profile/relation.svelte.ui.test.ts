// What you may do on someone's account, while your own grants can't be read: known (nothing waits
// for ever), but marked as unread, so no page says you lack a permission; read again on request.
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { session } from '$lib/tool/session.svelte';
import { forgetProfile, relationState } from './data.svelte';

let stop: (() => void) | undefined;
afterEach(() => {
  stop?.();
  forgetProfile();
  session.me = null;
  session.known = false;
});

describe('what you may do on someone’s account', () => {
  it('isn’t settled as nothing when your grants couldn’t be read', async () => {
    session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
    session.known = true;
    gql.mockRejectedValueOnce(new Error('Too many requests.'));
    let rel!: ReturnType<typeof relationState>;
    stop = $effect.root(() => {
      rel = relationState(() => 'O1');
    });
    flushSync();
    expect(rel.known).toBe(false);
    await vi.waitFor(() => expect(rel.known).toBe(true));
    expect(rel.failed).toBe(true);
    expect(rel.value.perms.size).toBe(0);

    gql.mockResolvedValueOnce({ editorOf: [{ account: { id: 'O1', displayName: 'quietoak', avatar: null }, permissions: ['EDITORS'], allSets: true, setIds: [] }] });
    rel.retry();
    flushSync();
    await vi.waitFor(() => expect(rel.failed).toBe(false));
    expect(rel.value.perms.has('EDITORS')).toBe(true);
  });
});
