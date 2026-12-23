// The Offline screen section and its store (ADR 0093): every state, uploading with progress, cancel, retry,
// refusals, looking again while the server works, and the switches.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import OfflineScreenSection from './OfflineScreenSection.svelte';
import { finished, follow, nextWait, offline, type Mine, type Screen } from './store.svelte';

const { gql, upload, probe } = vi.hoisted(() => ({ gql: vi.fn(), upload: vi.fn(), probe: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: (...a: unknown[]) => gql(...a),
  uploadOfflineScreen: (...a: unknown[]) => upload(...a),
  onSignedOut: () => () => {},
}));
vi.mock('./check', async (orig) => ({ ...(await orig<typeof import('./check')>()), probe: (...a: unknown[]) => probe(...a) }));

const one = (id: string, over: Partial<Screen> = {}): Screen =>
  ({ id, state: 'READY', progress: 100, errorCode: null, error: null, animated: true, width: 1920, height: 1080, durationMs: 8000, flashing: false,
    createdAt: '2026-12-21T10:00:00Z', posterUrl: `https://media.test/${id}.webp`, files: [{ height: 720, url: `https://media.test/${id}.mp4`, bytes: 100 }], ...over }) as Screen;
const answer = (over: Partial<Mine> = {}): Mine =>
  ({ enabled: true, subscribed: true, twitch: true, kick: true, uploadsLeft: 5, current: null, history: [], blocked: null,
    limits: { maxBytes: 104_857_600, minDurationMs: 1000, maxDurationMs: 15_000, minWidth: 1280, minHeight: 720, maxWidth: 3840, maxHeight: 2160, history: 3, uploadsPerDay: 5,
      formats: ['video/mp4', 'image/gif', 'image/png'] }, ...over }) as Mine;

let mine: Mine;
const calls = (name: string) => gql.mock.calls.filter(([doc]) => String(doc).includes(name)).map(([, v]) => v);
const clip = () => new File(['clip'], 'clip.mp4', { type: 'video/mp4' });
const pick = (file: File) => fireEvent.change(document.querySelector('input[type=file]')!, { target: { files: [file] } });

beforeEach(() => {
  Object.assign(offline, { mine: null, sending: null, problem: null, busy: null });
  mine = answer();
  gql.mockReset().mockImplementation(async (doc: unknown, v: Record<string, unknown>) => {
    const q = String(doc);
    if (q.includes('mutation SetOfflineScreenPlatforms')) return { setOfflineScreenPlatforms: (mine = { ...mine, ...v } as Mine) };
    if (q.includes('mutation SetOfflineScreen')) return { setOfflineScreen: (mine = { ...mine, current: mine.history.find((s) => s.id === v.id) ?? null }) };
    if (q.includes('mutation DeleteOfflineScreen')) {
      const history = mine.history.filter((s) => s.id !== v.id);
      return { deleteOfflineScreen: (mine = { ...mine, history, current: history.find((s) => s.id === mine.current?.id) ?? null }) };
    }
    return { myOfflineScreens: mine };
  });
  upload.mockReset();
  probe.mockReset().mockResolvedValue({ width: 1920, height: 1080, durationMs: 5000 });
  URL.createObjectURL = () => 'blob:clip';
  URL.revokeObjectURL = () => {};
  HTMLMediaElement.prototype.play = async () => {};
  HTMLMediaElement.prototype.pause = () => {};
  HTMLMediaElement.prototype.load = () => {};
});
afterEach(() => vi.useRealTimers());

const shown = async () => {
  render(OfflineScreenSection);
  return screen.findByTestId('offline-screen');
};

describe('the offline screen section', () => {
  it('is not there at all while the feature is off', async () => {
    mine = answer({ enabled: false });
    render(OfflineScreenSection);
    await waitFor(() => expect(offline.mine).not.toBeNull());
    expect(screen.queryByTestId('offline-screen')).toBeNull();
  });

  it('starts empty, with a place for each screen and the notes about Twitch and Kick', async () => {
    const el = await shown();
    expect(screen.getByText('Nothing set')).toBeTruthy();
    expect(screen.getAllByText('Empty')).toHaveLength(3);
    expect(el.textContent).toMatch(/Needs an offline picture set on your Twitch channel/);
    expect(el.textContent).toMatch(/Not shown on Kick yet, coming later/);
    expect((screen.getByRole('switch', { name: /Show my offline screen/ }) as HTMLInputElement).disabled).toBe(true);
  });

  it('uploads with a percentage, then hands over to the server', async () => {
    let progress = (_: number) => {};
    let done = () => {};
    upload.mockImplementation((_f, _t, p, o) => {
      progress = p;
      o.onstart('N1');
      return new Promise<void>((r) => (done = r));
    });
    const el = await shown();
    await pick(clip());
    await waitFor(() => expect(upload).toHaveBeenCalled());
    progress(0.42);
    await waitFor(() => expect(el.textContent).toMatch(/42%/));
    progress(1);
    expect((await screen.findAllByText('Finishing the upload')).length).toBeGreaterThan(0);
    mine = answer({ history: [one('N1', { state: 'CHECKING', progress: 0 })] });
    done();
    expect((await screen.findAllByText('Checking the file')).length).toBeGreaterThan(0);
    expect(offline.sending).toBeNull();
  });

  it('refuses here what can’t work, without sending it', async () => {
    await shown();
    probe.mockResolvedValue({ width: 1920, height: 1080, durationMs: 40_000 });
    await pick(clip());
    expect((await screen.findByRole('alert')).textContent).toMatch(/40 s long. The most is 15 s/);
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(screen.queryByRole('alert')).toBeNull();
    await pick(new File(['x'], 'a.txt', { type: 'text/plain' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/Use an MP4/);
    expect(upload).not.toHaveBeenCalled();
  });

  it('cancels an upload, lets go of it on the server, and says nothing went wrong', async () => {
    upload.mockImplementation((_f, _t, _p, o) => {
      o.onstart('N1');
      return new Promise((_, no) => o.signal.addEventListener('abort', () => no(new ApiError('Canceled.', 'aborted'))));
    });
    await shown();
    await pick(clip());
    await waitFor(() => expect(upload).toHaveBeenCalled());
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(offline.sending).toBeNull());
    expect(calls('mutation DeleteOfflineScreen')).toEqual([{ id: 'N1' }]);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('offers the same file again after a lost connection, not after a refusal', async () => {
    upload.mockRejectedValueOnce(new ApiError('Upload stalled.', 'stalled'));
    await shown();
    await pick(clip());
    await fireEvent.click(await screen.findByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(upload).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(offline.sending).toBeNull());
    upload.mockRejectedValueOnce(new ApiError('no', 'rate_limited'));
    await pick(clip());
    expect((await screen.findByRole('alert')).textContent).toMatch(/You can upload 5 times in 24 hours/);
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
  });

  it('shows the server’s failure from while you were away, until it is dismissed', async () => {
    mine = answer({ history: [one('F1', { state: 'FAILED', errorCode: 'too_small' })] });
    await shown();
    expect(screen.getByRole('alert').textContent).toMatch(/smaller than 1280×720/);
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(calls('mutation DeleteOfflineScreen')).toEqual([{ id: 'F1' }]);
  });

  it('switches off, back on, to another screen, and per platform', async () => {
    const a = one('A');
    mine = answer({ current: a, history: [a, one('B', { createdAt: '2026-12-19T10:00:00Z' })] });
    await shown();
    const on = screen.getByRole('switch', { name: /Show my offline screen/ }) as HTMLInputElement;
    await fireEvent.click(on);
    expect(await screen.findByText('Switched off')).toBeTruthy();
    await fireEvent.click(on);
    expect((await screen.findAllByText('In use')).length).toBeGreaterThan(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Use offline screen from 2026/12/19' }));
    await waitFor(() => expect(calls('mutation SetOfflineScreen(')).toEqual([{ id: null }, { id: 'A' }, { id: 'B' }]));
    await fireEvent.click(screen.getByRole('switch', { name: /On Kick/ }));
    await waitFor(() => expect(calls('mutation SetOfflineScreenPlatforms')).toEqual([{ kick: false }]));
  });

  it('puts a switch back when saving it failed', async () => {
    await shown();
    gql.mockRejectedValueOnce(new ApiError('down', 'offline'));
    const tw = screen.getByRole('switch', { name: /On Twitch/ }) as HTMLInputElement;
    await fireEvent.click(tw);
    await waitFor(() => expect(tw.disabled).toBe(false));
    expect(tw.checked).toBe(true);
  });

  it('says why nothing can be uploaded: not subscribed, stopped by staff, uploads used up', async () => {
    const a = one('A', { flashing: true });
    mine = answer({ subscribed: false, current: a, history: [a] });
    await shown();
    expect(screen.getByTestId('offline-subscribe').textContent).toMatch(/Yours are kept/);
    expect(screen.queryByRole('button', { name: 'Choose a file' })).toBeNull();
    offline.mine = answer({ blocked: { until: '2027-01-15T12:00:00Z' } });
    expect((await screen.findByTestId('offline-blocked')).textContent).toMatch(/until 2027\/01\/15/);
    offline.mine = answer({ uploadsLeft: 0, current: a, history: [a] });
    expect(await screen.findByText(/You’ve used your 5 uploads in 24 hours/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Choose a file' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/It flashes, so viewers get a still/)).toBeTruthy();
  });
});

describe('looking again while the server works', () => {
  it('waits longer each time nothing moved, up to 10 s', () => {
    expect(nextWait(1500, false)).toBe(2250);
    expect(nextWait(9000, false)).toBe(10_000);
    expect(nextWait(9000, true)).toBe(1500);
  });

  it('asks nothing in a hidden tab, and at once when it is back', async () => {
    vi.useFakeTimers();
    mine = answer({ history: [one('N', { state: 'CONVERTING', progress: 10 })] });
    offline.mine = mine;
    let hidden = false;
    const spy = vi.spyOn(document, 'hidden', 'get').mockImplementation(() => hidden);
    const stop = follow();
    await vi.advanceTimersByTimeAsync(1500);
    expect(gql).toHaveBeenCalledTimes(1);
    hidden = true;
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(gql).toHaveBeenCalledTimes(1);
    hidden = false;
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(gql).toHaveBeenCalledTimes(2);
    stop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(gql).toHaveBeenCalledTimes(2);
    spy.mockRestore();
  });

  it('keeps the one in use in the history when it is older than the rest', () => {
    const old = one('OLD');
    const list = [one('1'), one('2'), one('3'), old];
    expect(finished(answer({ current: old, history: list }), 3).map((s) => s.id)).toEqual(['1', '2', 'OLD']);
    expect(finished(answer({ current: list[0], history: [one('X', { state: 'CHECKING' }), ...list] }), 3).map((s) => s.id)).toEqual(['1', '2', '3']);
  });
});
