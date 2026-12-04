// The picture reporter (ADR 0054): who is looking, and an already-open report counted as sent.
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { gql, sess } = vi.hoisted(() => ({ gql: vi.fn(), sess: { known: true, failed: false, me: { id: 'M' } as unknown } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', () => ({ session: sess }));

import { ApiError } from '$lib/api';
import { PictureReporter } from './picture-report.svelte';

beforeEach(() => {
  gql.mockReset();
  Object.assign(sess, { known: true, failed: false, me: { id: 'M' } });
});

describe('PictureReporter', () => {
  it('knows who is looking', () => {
    const r = new PictureReporter('A');
    expect(r.who).toBe('in');
    sess.me = null;
    expect(r.who).toBe('out');
    sess.failed = true;
    expect(r.who).toBe('none');
    sess.known = false;
    expect(r.who).toBe('loading');
  });

  it('sends the reason for the account', async () => {
    gql.mockResolvedValue({ reportPicture: { id: 'R' } });
    const r = new PictureReporter('A');
    await r.report('Someone else');
    expect(gql).toHaveBeenCalledWith(expect.anything(), { accountId: 'A', reason: 'Someone else' });
    expect(r.reported).toBe(true);
    expect(r.already).toBe(false);
  });

  it('says already reported rather than failing', async () => {
    gql.mockRejectedValue(new ApiError('x', 'already_reported'));
    const r = new PictureReporter('A');
    await r.report('Again');
    expect(r.already).toBe(true);
    expect(r.reported).toBe(true);
  });

  it('lets other failures through', async () => {
    gql.mockRejectedValue(new ApiError('x', 'own_account'));
    const r = new PictureReporter('A');
    await expect(r.report('Me')).rejects.toBeTruthy();
    expect(r.reported).toBe(false);
  });
});
