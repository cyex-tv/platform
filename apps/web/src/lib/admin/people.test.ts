// The staff account search: nobody found is only said when every lookup answered.
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

import { searchStaffPeople } from './people';

const signal = new AbortController().signal;
/** The name search finds nobody; the exact login on each platform answers what the case says. */
const answers = (byPlatform: Record<string, () => unknown>) =>
  gql.mockImplementation(async (doc: unknown, vars: { platform?: string }) => {
    if (String(doc).includes('searchAccounts')) return { searchAccounts: { items: [], total: 0 } };
    return { channelByLogin: byPlatform[vars.platform!]() };
  });
const fail = () => {
  throw new Error('Too many requests.');
};

beforeEach(() => {
  gql.mockReset();
});

describe('the staff account search', () => {
  it('fails when a login couldn’t be looked up, instead of finding nobody', async () => {
    answers({ TWITCH: () => null, KICK: fail });
    await expect(searchStaffPeople('nora', signal)).rejects.toThrow('Too many requests.');
  });

  it('gives who it found on one platform while the other didn’t answer, and nobody when both say so', async () => {
    const account = { id: 'A1', displayName: 'nora', avatar: null };
    answers({ TWITCH: () => ({ platform: 'TWITCH', login: 'nora', account }), KICK: fail });
    expect(await searchStaffPeople('@Nora', signal)).toEqual([{ account, identities: [{ platform: 'TWITCH', login: 'nora' }] }]);
    answers({ TWITCH: () => null, KICK: () => null });
    expect(await searchStaffPeople('nora', signal)).toEqual([]);
  });
});
