// Another tab signed in as someone else: a page that acts for the account it shows notices when it is
// told (the account the other tab keeps) or looked at again, and loads again before it sends anything.
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

import { ApiError } from '$lib/api';
import { again, stillMe, watchAccount } from './same-account';
import { session } from './session.svelte';

const signedInAs = (id: string) => gql.mockResolvedValue({ me: { id } });
const kept = (key: string | null, newValue: string | null) => window.dispatchEvent(new StorageEvent('storage', { key, newValue }));
const back = () => window.dispatchEvent(new Event('focus'));

let load: MockInstance<typeof again.load>;
let stop: () => void = () => {};
beforeEach(() => {
  gql.mockReset();
  load = vi.spyOn(again, 'load').mockImplementation(() => {});
});
afterEach(() => {
  stop();
  stop = () => {};
  session.me = null;
  vi.restoreAllMocks();
});

describe('a page that shows an account', () => {
  it('loads again as soon as another tab keeps someone else', () => {
    stop = watchAccount(() => 'X');
    kept('cyexMe', 'X');
    kept('cyexTheme', 'Y');
    // Signed out over there: this page hears that from its own next step.
    kept('cyexMe', null);
    expect(load).not.toHaveBeenCalled();
    kept('cyexMe', 'Y');
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('asks who is signed in when the window comes back, and a step waits for the answer', async () => {
    let answer!: (v: unknown) => void;
    gql.mockReturnValue(new Promise((r) => (answer = r)));
    stop = watchAccount(() => 'X', undefined, true);
    // Nothing happened since the page asked: no extra request.
    expect(await stillMe()).toBe(true);
    expect(gql).not.toHaveBeenCalled();
    back();
    const step = stillMe();
    expect(gql).toHaveBeenCalledTimes(1);
    answer({ me: { id: 'Y' } });
    expect(await step).toBe(false);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('asks before its first step when the site read the account earlier, once while it stays in front', async () => {
    signedInAs('X');
    stop = watchAccount(() => 'X');
    expect(await stillMe()).toBe(true);
    expect(await stillMe()).toBe(true);
    expect(gql).toHaveBeenCalledTimes(1);
    stop();
    // Another tab signed in as someone else while this one was on a page that doesn't watch.
    signedInAs('Y');
    stop = watchAccount(() => 'X');
    expect(await stillMe()).toBe(false);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('goes on as before when it is still the same account', async () => {
    signedInAs('X');
    stop = watchAccount(() => 'X');
    back();
    expect(await stillMe()).toBe(true);
    expect(await stillMe()).toBe(true);
    expect(gql).toHaveBeenCalledTimes(1);
    expect(load).not.toHaveBeenCalled();
  });

  it('leaves an open payment window alone, and loads again at the next step', async () => {
    signedInAs('Y');
    let paying = true;
    stop = watchAccount(() => 'X', () => paying);
    kept('cyexMe', 'Y');
    back();
    await vi.waitFor(() => expect(gql).toHaveBeenCalled());
    await Promise.resolve();
    expect(load).not.toHaveBeenCalled();
    paying = false;
    expect(await stillMe()).toBe(false);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('fails the step when nobody can say who is signed in, and asks again at the next', async () => {
    gql.mockRejectedValue(new ApiError('cyex.tv didn’t answer.', 'offline'));
    stop = watchAccount(() => 'X');
    back();
    await expect(stillMe()).rejects.toThrow('didn’t answer');
    signedInAs('X');
    expect(await stillMe()).toBe(true);
    expect(load).not.toHaveBeenCalled();
  });

  it('lets the step go on when nobody is signed in any more: its own answer says so', async () => {
    gql.mockRejectedValue(new ApiError('Sign in to use this.', 'signed_out'));
    stop = watchAccount(() => 'X');
    back();
    expect(await stillMe()).toBe(true);
    expect(load).not.toHaveBeenCalled();
  });

  it('stops watching when the page is left', async () => {
    signedInAs('Y');
    watchAccount(() => 'X')();
    kept('cyexMe', 'Y');
    back();
    expect(await stillMe()).toBe(true);
    expect(gql).not.toHaveBeenCalled();
    expect(load).not.toHaveBeenCalled();
  });
});

describe('a step on a page that doesn’t watch', () => {
  it('asks every time whether the account in the header is still the one', async () => {
    Object.assign(session, { me: { id: 'X' } });
    signedInAs('X');
    expect(await stillMe()).toBe(true);
    expect(await stillMe()).toBe(true);
    expect(gql).toHaveBeenCalledTimes(2);
    expect(load).not.toHaveBeenCalled();
    signedInAs('Y');
    expect(await stillMe()).toBe(false);
    expect(load).toHaveBeenCalledTimes(1);
  });
});
