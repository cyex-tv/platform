// The upload form's "Keep unlisted" tickbox (ADR 0041, amendment 2): only when the account the
// upload goes to has instant approval (`uploadQuota.instantApproval`, at the threshold or the staff
// flag), with a link to the listing guidelines; ticked, the form sends `keep_unlisted=true`.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import UploadDropHarness from '../test/UploadDropHarness.svelte';
import { session } from '$lib/tool/session.svelte';
import { uploadForm } from '$lib/api';

const { gql, quota } = vi.hoisted(() => ({ gql: vi.fn(), quota: { instantApproval: false } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
URL.createObjectURL = () => 'blob:x';
URL.revokeObjectURL = () => {};

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) =>
    String(doc).includes('uploadQuota')
      ? { uploadQuota: { accountId: 'ME', uploadsThisHour: 0, uploadsPerHour: 20, pending: 0, pendingMax: 20, ...quota } }
      : Promise.reject(new Error('not in this test')),
  );
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
});

describe('Keep unlisted on the upload form', () => {
  it('is not offered below the threshold', async () => {
    quota.instantApproval = false;
    render(UploadDropHarness);
    expect(await screen.findByTestId('review-note')).toBeTruthy();
    await waitFor(() => expect(gql).toHaveBeenCalled());
    expect(screen.queryByTestId('keep-unlisted')).toBeNull();
    expect(screen.getByTestId('review-note').textContent).toContain('goes to review');
  });

  it('is offered with instant approval, links to the listing guidelines, and says what ticking it does', async () => {
    quota.instantApproval = true;
    render(UploadDropHarness);
    const box = (await screen.findByTestId('flag-keep-unlisted')) as HTMLInputElement;
    expect(box.checked).toBe(false);
    expect(screen.getByRole('checkbox', { name: 'Keep unlisted' })).toBe(box);
    const link = screen.getByRole('link', { name: /What gets approved for listing/ }) as HTMLAnchorElement;
    expect(link.getAttribute('href')).toBe('/guidelines#listing');
    expect(link.target).toBe('_blank');
    expect(screen.getByTestId('review-note').textContent).toContain('Instant approval');
    await fireEvent.click(box);
    expect(box.checked).toBe(true);
    expect(screen.getByTestId('review-note').textContent).toContain('No listing review');
  });
});

describe('the upload form data', () => {
  it('sends keep_unlisted only when ticked', () => {
    const file = new Blob(['x']);
    expect(uploadForm(file, 'a', [], { keepUnlisted: true }).get('keep_unlisted')).toBe('true');
    expect(uploadForm(file, 'a', [], { keepUnlisted: false }).get('keep_unlisted')).toBeNull();
    expect(uploadForm(file, 'a', []).get('keep_unlisted')).toBeNull();
  });
});
