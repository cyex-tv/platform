// The upload form's "Seasonal version" option (ADR 0063): offered to signed-in accounts once
// `seasonalPermit` answers; ticked, it asks for the season and the original, shows the two side by
// side, makes the upload public (Private and Keep unlisted off) and sends `seasonalSeason` and
// `seasonalOriginal`. Refused, the box is off with the API's reason.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import UploadDropHarness from '../test/UploadDropHarness.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql, uploadEmote, goto, notify, state } = vi.hoisted(() => ({
  gql: vi.fn(),
  uploadEmote: vi.fn(),
  goto: vi.fn(),
  notify: vi.fn(),
  state: { permit: null as unknown, instant: false },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: (...a: unknown[]) => goto(...a), beforeNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search') } }));
vi.mock('$lib/tool/notices.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/notices.svelte')>()), notify: (...a: unknown[]) => notify(...a) }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: (...a: unknown[]) => gql(...a),
  fetchWith: (signal: AbortSignal) => ({ signal }),
  uploadEmote: (...a: unknown[]) => uploadEmote(...a),
  onSignedOut: () => () => {},
}));
URL.createObjectURL = () => 'blob:x';
URL.revokeObjectURL = () => {};
globalThis.createImageBitmap = (async () => ({ width: 64, height: 64, close() {} })) as unknown as typeof createImageBitmap;

const season = (id: string, key: string, name: string, retired = false) => ({ id, key, name, defaultStart: '12-01', defaultEnd: '12-26', moving: false, retired, years: [] });
const peepo = {
  id: 'O1', name: 'peepoHappy', state: 'APPROVED', processing: 'READY', animated: false, tags: [], host: 'https://cdn.example.test/O1',
  createdAt: '2026-01-01T00:00:00.000Z', channelCount: 4, visibility: 'PUBLIC',
  approvals: { publicListing: 'APPROVED', personalUse: 'APPROVED', listingRequested: true },
  flags: { zeroWidth: false, private: false, wide: false }, owner: { id: 'A2', displayName: 'quietoak', avatar: null }, deleted: null,
  files: [{ name: '1x.webp', format: 'WEBP', scale: 1, width: 32, height: 32, size: 900, isStatic: false }],
};
const png = () => new File([new Uint8Array(40)], 'peepo-snow.png', { type: 'image/png', lastModified: 1 });

beforeEach(() => {
  gql.mockReset();
  uploadEmote.mockReset();
  goto.mockReset();
  notify.mockReset();
  state.instant = false;
  state.permit = { allowed: true, code: null, message: null, reviewer: false, allowedFrom: null };
  gql.mockImplementation(async (doc: unknown) => {
    const q = String(JSON.stringify(doc));
    if (q.includes('seasonalPermit')) return { seasonalPermit: state.permit };
    if (q.includes('seasons(')) return { seasons: [season('S1', 'christmas', 'Christmas'), season('S2', 'halloween', 'Halloween'), season('S3', 'old', 'Old', true)] };
    if (q.includes('uploadQuota')) return { uploadQuota: { accountId: 'ME', uploadsThisHour: 0, uploadsPerHour: 20, pending: 0, pendingMax: 20, instantApproval: state.instant } };
    if (q.includes('quickSearch')) return { quickSearch: { emotes: [peepo], users: [] } };
    return new Promise(() => {});
  });
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
});

async function pickOriginal(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByRole('combobox', { name: 'Version of' }), 'peepo');
  await user.click(await screen.findByRole('option', { name: /peepoHappy/ }));
}

describe('Seasonal version on the upload form, allowed', () => {
  it('asks for the season and the original once added, and makes the upload public', async () => {
    state.instant = true;
    const user = userEvent.setup();
    render(UploadDropHarness);
    const box = (await screen.findByTestId('flag-seasonal')) as HTMLButtonElement;
    expect(box.disabled).toBe(false);
    expect(screen.queryByRole('combobox', { name: 'Version of' })).toBeNull();
    await waitFor(() => expect(screen.getByTestId('flag-keep-unlisted')).toBeTruthy());
    await user.click(screen.getByRole('checkbox', { name: /Private/ }));
    await user.click(box);
    // Retired seasons aren't offered.
    const select = screen.getByRole('combobox', { name: 'Season' }) as HTMLSelectElement;
    expect([...select.options].map((o) => o.textContent)).toEqual(['Christmas', 'Halloween']);
    expect(screen.getByRole('combobox', { name: 'Version of' })).toBeTruthy();
    expect(screen.getByTestId('review-note').textContent).toMatch(/reviewed by hand/);
    // Public only: Private is unticked and locked, Keep unlisted is off and locked, no instant approval.
    const priv = screen.getByRole('checkbox', { name: /Private/ }) as HTMLInputElement;
    expect([priv.checked, priv.disabled]).toEqual([false, true]);
    expect(document.getElementById(priv.getAttribute('aria-describedby')!)!.textContent).toMatch(/seasonal version is public/);
    const keep = screen.getByTestId('flag-keep-unlisted') as HTMLInputElement;
    expect([keep.checked, keep.disabled]).toEqual([false, true]);
  });

  it('shows the new file beside the original, and sends the season and the original', async () => {
    uploadEmote.mockResolvedValue({ id: 'E9', name: 'peepoSnow', state: 'PENDING' });
    const user = userEvent.setup();
    render(UploadDropHarness);
    await fireEvent.drop(document.querySelector('.drop')!, { dataTransfer: { files: [png()] } });
    await user.click(await screen.findByTestId('flag-seasonal'));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Season' }), 'halloween');
    await pickOriginal(user);
    const compare = await screen.findByTestId('seasonal-compare');
    expect(within(compare).getByAltText('This upload').getAttribute('src')).toBe('blob:x');
    expect(compare.textContent).toMatch(/peepoHappy\s*Original/);
    expect(compare.textContent).toMatch(/peepoHappy\s*Halloween/);
    await user.click(screen.getByRole('checkbox', { name: /I accept/ }));
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    await waitFor(() => expect(uploadEmote).toHaveBeenCalled());
    expect(uploadEmote.mock.calls[0][3]).toEqual({ zeroWidth: false, visibility: 'PUBLIC', keepUnlisted: false, seasonalSeason: 'halloween', seasonalOriginal: 'O1' });
    // "Emote in review": the link waits for the emote's own approval.
    await waitFor(() => expect(notify).toHaveBeenCalled());
    expect(String(notify.mock.calls[0][0])).toMatch(/in review.*Halloween link to .*peepoHappy.* is reviewed on its own/);
  });

  it('won’t upload without the original', async () => {
    const user = userEvent.setup();
    render(UploadDropHarness);
    await fireEvent.drop(document.querySelector('.drop')!, { dataTransfer: { files: [png()] } });
    await user.click(await screen.findByTestId('flag-seasonal'));
    await user.click(screen.getByRole('checkbox', { name: /I accept/ }));
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Pick the original emote.');
    expect(uploadEmote).not.toHaveBeenCalled();
  });

  it('sends no seasonal fields when removed again', async () => {
    uploadEmote.mockResolvedValue({ id: 'E9', name: 'peepoSnow', state: 'PENDING' });
    const user = userEvent.setup();
    render(UploadDropHarness);
    await fireEvent.drop(document.querySelector('.drop')!, { dataTransfer: { files: [png()] } });
    const box = await screen.findByTestId('flag-seasonal');
    await user.click(box);
    await pickOriginal(user);
    await user.click(box);
    expect(screen.queryByTestId('seasonal-compare')).toBeNull();
    await user.click(screen.getByRole('checkbox', { name: /I accept/ }));
    await user.click(screen.getByRole('button', { name: 'Upload' }));
    await waitFor(() => expect(uploadEmote).toHaveBeenCalled());
    expect(uploadEmote.mock.calls[0][3]).toEqual({ zeroWidth: false, visibility: 'PUBLIC', keepUnlisted: false });
  });
});

describe('Seasonal version on the upload form, refused', () => {
  it('is off with the reason and the day it opens for a new account', async () => {
    state.permit = { allowed: false, code: 'account_too_new', message: 'Accounts can suggest seasonal versions once they are 14 days old.', reviewer: false, allowedFrom: '2026-12-14T12:00:00.000Z' };
    render(UploadDropHarness);
    const box = (await screen.findByTestId('flag-seasonal')) as HTMLButtonElement;
    expect(box.disabled).toBe(true);
    const why = screen.getByTestId('seasonal-refused');
    expect(why.textContent).toBe('Accounts can suggest seasonal versions once they are 14 days old. You can from 2026/12/14.');
    expect(box.getAttribute('aria-describedby')).toBe(why.id);
    expect(screen.queryByRole('combobox', { name: 'Version of' })).toBeNull();
  });

  it('says the standing reason as the API words it', async () => {
    state.permit = { allowed: false, code: 'not_in_good_standing', message: 'Your account can’t suggest seasonal versions right now.', reviewer: false, allowedFrom: null };
    render(UploadDropHarness);
    expect((await screen.findByTestId('seasonal-refused')).textContent).toBe('Your account can’t suggest seasonal versions right now.');
    expect((screen.getByTestId('flag-seasonal') as HTMLButtonElement).disabled).toBe(true);
  });

  it('is not offered signed out', async () => {
    session.me = null;
    render(UploadDropHarness);
    await Promise.resolve();
    expect(screen.queryByTestId('seasonal-option')).toBeNull();
  });
});
