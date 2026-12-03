import { beforeEach, describe, expect, it, vi } from 'vitest';

// The header's subscribed flag is a second, tolerant query; these tests are about the account query,
// so it is answered apart and not counted.
const gql = vi.fn();
const flag = vi.fn();
vi.mock('$lib/api', () => ({
  gql: (doc: { toString(): string }, ...a: unknown[]) => (String(doc).includes('MySubscribed') ? flag(...a) : gql(doc, ...a)),
  onSignedOut: () => () => {},
}));

const { forgetMe, isAdmin, loadMe, session } = await import('./session.svelte');

const me = (id: string, permissions: string[] = []) => ({ me: { id, createdAt: '', permissions, identities: [] } });

describe('loadMe', () => {
  beforeEach(() => {
    forgetMe();
    gql.mockReset();
    flag.mockReset();
    flag.mockResolvedValue({ me: { id: 'a', subscribed: false } });
  });

  it('shares one request between callers', async () => {
    gql.mockResolvedValue(me('a'));
    const [x, y] = await Promise.all([loadMe(), loadMe()]);
    await loadMe();
    expect(gql).toHaveBeenCalledTimes(1);
    expect(x).toBe(y);
    expect(session.me?.id).toBe('a');
  });

  it('asks again when fresh, and the fresh answer wins', async () => {
    gql.mockResolvedValueOnce(me('a')).mockResolvedValueOnce(me('b'));
    await loadMe();
    expect((await loadMe({ fresh: true })).id).toBe('b');
    expect(gql).toHaveBeenCalledTimes(2);
    expect(session.me?.id).toBe('b');
  });

  it("doesn't keep a failure", async () => {
    gql.mockRejectedValueOnce(new Error('down')).mockResolvedValueOnce(me('a'));
    await expect(loadMe()).rejects.toThrow('down');
    expect((await loadMe()).id).toBe('a');
    expect(gql).toHaveBeenCalledTimes(2);
  });

  it('marks a failure that is not signed out, and clears it on the next answer', async () => {
    gql.mockRejectedValueOnce(new Error('down')).mockResolvedValueOnce(me('a'));
    await expect(loadMe()).rejects.toThrow('down');
    expect(session.failed).toBe(true);
    await loadMe();
    expect(session.failed).toBe(false);
  });

  it('is not failed when signed out', async () => {
    gql.mockRejectedValueOnce(Object.assign(new Error('signed out'), { code: 'signed_out' }));
    await expect(loadMe()).rejects.toThrow();
    expect(session.known).toBe(true);
    expect(session.failed).toBe(false);
  });

  it('forgets after sign-out', async () => {
    gql.mockResolvedValue(me('a'));
    await loadMe();
    forgetMe();
    expect(session.me).toBeNull();
    await loadMe();
    expect(gql).toHaveBeenCalledTimes(2);
  });
});

describe('isAdmin', () => {
  it('is true for any admin permission', () => {
    expect(isAdmin(null)).toBe(false);
    expect(isAdmin({ permissions: ['emotes.upload'] })).toBe(false);
    expect(isAdmin({ permissions: ['audit.view'] })).toBe(true);
  });
});

describe('the subscribed flag', () => {
  beforeEach(() => {
    forgetMe();
    gql.mockReset();
    flag.mockReset();
  });

  it('arrives after the account and joins it', async () => {
    gql.mockResolvedValue(me('a'));
    flag.mockResolvedValue({ me: { id: 'a', subscribed: true } });
    await loadMe();
    await vi.waitFor(() => expect(session.me?.subscribed).toBe(true));
  });

  it('is false, quietly, when the query fails', async () => {
    gql.mockResolvedValue(me('a'));
    flag.mockRejectedValue(new Error('down'));
    await loadMe();
    await Promise.resolve();
    expect(session.me?.id).toBe('a');
    expect(session.me?.subscribed ?? false).toBe(false);
  });
});
