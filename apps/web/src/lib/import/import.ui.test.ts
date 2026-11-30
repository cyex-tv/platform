// The emote import's screens (ADR 0043): the sign-up prompt's rules, the platform choice, the
// steps with their tabs and skips, Customize's picking and views, and the progress reads.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '$lib/tool/session.svelte';
import ImportPrompt from './ImportPrompt.svelte';
import ImportDialog from './ImportDialog.svelte';
import { importFlow, timing } from './import.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: () => {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const src = (provider: string, name: string, o: Record<string, unknown> = {}) => ({
  provider, name, available: true, reason: null, message: null, importable: 0, alreadyImported: 0, note: null, runningJobId: null, ...o,
});
const em = (id: string, o: Record<string, unknown> = {}) => ({
  externalId: id, name: id, tags: [], animated: false, width: 32, height: 32, originListing: 'Listed publicly on 7TV', originPersonal: 'Approved for personal use on 7TV',
  publicListing: 'APPROVED', personalUse: 'APPROVED', personalReason: null, private: false, zeroWidth: false, notes: [], previewUrl: 'https://cdn.7tv.app/x.webp',
  alreadyImported: false, emoteId: null, checked: true, ...o,
});

let seen = false;
let sources: ReturnType<typeof src>[] = [];
const previews: Record<string, ReturnType<typeof em>[]> = {};
let reads = 0;
const op = (doc: unknown) => /(query|mutation) (\w+)/.exec(String(doc))?.[2] ?? '';
const job = (provider: string, ids: string[], done: number) => ({
  id: `J-${provider}`, provider, state: done >= ids.length ? 'DONE' : 'RUNNING', total: ids.length, done, imported: done, skipped: 0, failed: 0, error: null,
  createdAt: '', finishedAt: null, items: ids.slice(0, done).map((id) => ({ externalId: id, name: id, outcome: 'IMPORTED', reason: null, emoteId: `E-${id}` })),
});
const started: { provider: string; ids: string[] }[] = [];

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
  seen = false;
  reads = 0;
  started.length = 0;
  sources = [src('SEVEN_TV', '7TV', { importable: 4, alreadyImported: 1 }), src('BTTV', 'BTTV', { available: false, reason: 'NOT_LINKED', message: 'Link your Twitch account to import from BTTV.' }), src('FFZ', 'FFZ', { importable: 2 })];
  previews.SEVEN_TV = [em('a'), em('b'), em('c', { private: true, checked: false }), em('d', { personalUse: 'DENIED', personalReason: 'Personal emotes can’t be wider than 3:1.', notes: ['Wider than 3:1.'] }), em('old', { alreadyImported: true, checked: false, emoteId: 'E-old' })];
  previews.FFZ = [em('f1'), em('f2')];
  importFlow.open = false;
  importFlow.parts = [];
  timing.wait = () => Promise.resolve();
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, v: Record<string, any>) => {
    switch (op(doc)) {
      case 'ImportPromptSeen':
        return { me: { id: 'ME', importPromptSeen: seen } };
      case 'DismissImportPrompt':
        seen = true;
        return { dismissImportPrompt: true };
      case 'ImportSources':
        return { importSources: sources };
      case 'ImportPreview':
        return { importPreview: { provider: v.provider, note: null, maxPerImport: 1000, emotes: previews[v.provider] } };
      case 'StartImport':
        started.push({ provider: v.input.provider, ids: v.input.externalIds });
        return { startImport: job(v.input.provider, v.input.externalIds, 0) };
      case 'ImportJob': {
        reads += 1;
        const s = started.find((x) => `J-${x.provider}` === v.id)!;
        const n = reads;
        return { importJob: job(s.provider, s.ids, Math.min(s.ids.length, n)) };
      }
    }
    throw new Error(`not in this test: ${op(doc)}`);
  });
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
});

const calls = (name: string) => gql.mock.calls.filter((c) => op(c[0]) === name);
const dialogOpen = () => document.querySelector('dialog[open]');

describe('the sign-up prompt', () => {
  it('offers the import with the counts when something is importable and it wasn’t dismissed', async () => {
    render(ImportPrompt);
    expect(await screen.findByText('We found 4 emotes you uploaded on 7TV and 2 on FFZ. Bring them over?')).toBeTruthy();
    expect(dialogOpen()).toBeTruthy();
  });

  it('never shows once dismissed', async () => {
    seen = true;
    render(ImportPrompt);
    await waitFor(() => expect(calls('ImportPromptSeen').length).toBe(1));
    await new Promise((r) => setTimeout(r, 0));
    expect(dialogOpen()).toBeNull();
    expect(calls('ImportSources').length).toBe(0);
  });

  it('never shows with nothing to import, and isn’t dismissed then', async () => {
    sources = [src('SEVEN_TV', '7TV', { importable: 0, alreadyImported: 3 }), src('FFZ', 'FFZ', { available: false, message: 'Down.' })];
    render(ImportPrompt);
    await waitFor(() => expect(calls('ImportSources').length).toBe(1));
    await new Promise((r) => setTimeout(r, 0));
    expect(dialogOpen()).toBeNull();
    expect(calls('DismissImportPrompt').length).toBe(0);
  });

  it('Import dismisses it and opens the import', async () => {
    render(ImportPrompt);
    await fireEvent.click(await screen.findByRole('button', { name: 'Import' }));
    expect(importFlow.open).toBe(true);
    await waitFor(() => expect(calls('DismissImportPrompt').length).toBe(1));
  });

  it('Not now dismisses it too, once', async () => {
    render(ImportPrompt);
    await fireEvent.click(await screen.findByRole('button', { name: 'Not now' }));
    expect(importFlow.open).toBe(false);
    await waitFor(() => expect(calls('DismissImportPrompt').length).toBe(1));
    expect(dialogOpen()).toBeNull();
  });
});

async function openFlow() {
  render(ImportDialog);
  importFlow.open = true;
  return screen.findByRole('heading', { name: 'Where from?' });
}
const tab = (name: RegExp) => screen.getByRole('tab', { name });

describe('the platform choice', () => {
  it('lists only platforms with emotes, with counts; the others say why', async () => {
    await openFlow();
    expect(screen.getByRole('checkbox', { name: /7TV.*4 emotes to bring in, 1 already here/ })).toBeTruthy();
    expect(screen.getByRole('checkbox', { name: /FFZ.*2 emotes/ })).toBeTruthy();
    expect(screen.queryByRole('checkbox', { name: /BTTV/ })).toBeNull();
    expect(screen.getByText(/Link your Twitch account to import from BTTV/)).toBeTruthy();
  });

  it('Continue goes through the chosen ones only', async () => {
    await openFlow();
    await fireEvent.click(screen.getByRole('checkbox', { name: /FFZ/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(screen.getAllByRole('tab').map((t) => t.querySelector('.tab-name')?.textContent)).toEqual(['7TV', 'Summary']);
  });

  it('with nothing importable, it says so and has no Continue', async () => {
    sources = [src('SEVEN_TV', '7TV', { alreadyImported: 2 })];
    await openFlow();
    expect(screen.getByText('Nothing to import')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Continue' })).toBeNull();
  });

  it('a failed load can be tried again', async () => {
    const { ApiError } = await import('$lib/api');
    gql.mockImplementationOnce(async () => {
      throw new ApiError('We couldn’t reach 7TV.', 'import_unavailable');
    });
    render(ImportDialog);
    importFlow.open = true;
    expect(await screen.findByText('Couldn’t reach it')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Where from?' })).toBeTruthy();
  });
});

async function toSteps() {
  await openFlow();
  await fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
  await screen.findByRole('radio', { name: /Import all \(4\)/ });
}

describe('switching and skipping', () => {
  it('Import all takes the private ones too, and every count agrees', async () => {
    await toSteps();
    expect(document.querySelector('.all b')?.textContent).toBe('4 emotes');
    expect(screen.getByText(/1 comes in private/)).toBeTruthy();
    expect(screen.queryByText(/private emotes? (is|are) left out/)).toBeNull();
    expect(screen.getByText(/1 is here already/)).toBeTruthy();
    expect(tab(/7TV/).textContent).toContain('4');
  });

  it('Next goes to the next platform, the tabs jump freely', async () => {
    await toSteps();
    await fireEvent.click(screen.getByRole('button', { name: 'Next: FFZ' }));
    expect(tab(/FFZ/).getAttribute('aria-selected')).toBe('true');
    await fireEvent.click(tab(/7TV/));
    expect(tab(/7TV/).getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(tab(/7TV/), { key: 'End' });
    expect(tab(/Summary/).getAttribute('aria-selected')).toBe('true');
  });

  it('Skip this platform leaves it out; Include again brings it back', async () => {
    await toSteps();
    await fireEvent.click(screen.getByRole('button', { name: 'Skip this platform' }));
    expect(tab(/FFZ/).getAttribute('aria-selected')).toBe('true');
    expect(tab(/7TV/).textContent).toContain('skipped');
    await fireEvent.click(screen.getByRole('button', { name: 'Review' }));
    expect(screen.getByRole('button', { name: 'Start import (2)' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Include again' }));
    expect(tab(/7TV/).getAttribute('aria-selected')).toBe('true');
    await fireEvent.click(tab(/Summary/));
    expect(screen.getByRole('button', { name: 'Start import (6)' })).toBeTruthy();
  });

  it('Skip all goes to the summary with nothing to start', async () => {
    await toSteps();
    await fireEvent.click(screen.getByRole('button', { name: 'Skip all' }));
    expect(tab(/Summary/).getAttribute('aria-selected')).toBe('true');
    expect(screen.getByText('Nothing is picked to import.')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Start import' }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('customize', () => {
  async function custom() {
    await toSteps();
    await fireEvent.click(screen.getByRole('radio', { name: 'Customize' }));
    return screen.getByRole('list', { name: 'Your emotes on 7TV' });
  }
  const box = (name: string) => screen.getByRole('checkbox', { name: new RegExp(`^${name}`) });
  const checked = () => screen.getAllByRole('checkbox').filter((c) => c.getAttribute('aria-checked') === 'true').map((c) => c.textContent?.trim().split(/\s|,/)[0]);

  it('starts with everything ticked, private ones too; imported ones can’t be picked', async () => {
    const list = await custom();
    expect(checked()).toEqual(['a', 'b', 'c', 'd']);
    expect(document.querySelector('.count')?.textContent?.trim()).toBe('4 of 4 selected');
    expect(within(list).queryByRole('checkbox', { name: /^old/ })).toBeNull();
    expect(within(list).getByText(/Already imported/)).toBeTruthy();
  });

  it('click toggles, Shift+click picks a range, Select none and Select all', async () => {
    await custom();
    await fireEvent.click(screen.getByRole('button', { name: 'Select none' }));
    expect(checked()).toEqual([]);
    await fireEvent.click(box('a'));
    await fireEvent.click(box('d'), { shiftKey: true });
    expect(checked()).toEqual(['a', 'b', 'c', 'd']);
    await fireEvent.click(box('b'));
    expect(checked()).toEqual(['a', 'c', 'd']);
    await fireEvent.click(screen.getByRole('button', { name: 'Select none' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Select all' }));
    expect(checked()).toEqual(['a', 'b', 'c', 'd']);
  });

  it('Space toggles the focused one; Ctrl+A picks all', async () => {
    const list = await custom();
    await fireEvent.keyDown(box('a'), { key: ' ' });
    expect(checked()).toEqual(['b', 'c', 'd']);
    await fireEvent.keyDown(list, { key: 'a', ctrlKey: true });
    expect(checked()).toEqual(['a', 'b', 'c', 'd']);
  });

  it('the list shows what the platform said and what it gets here', async () => {
    await custom();
    expect(screen.queryByText(/Personal emotes can’t be wider than 3:1/)).toBeNull();
    await fireEvent.click(screen.getByRole('radio', { name: 'List' }));
    expect(screen.getAllByText('Listed publicly on 7TV. Approved for personal use on 7TV.').length).toBe(4);
    expect(screen.getByText(/Personal use: denied \(Personal emotes can’t be wider than 3:1\)/)).toBeTruthy();
    expect(screen.getByText('Wider than 3:1.')).toBeTruthy();
    expect(screen.getAllByText(/32 × 32 px/).length).toBeGreaterThan(0);
    await fireEvent.click(screen.getByRole('radio', { name: 'Grid' }));
    expect(screen.queryByText('Wider than 3:1.')).toBeNull();
  });
});

describe('progress', () => {
  it('starts each platform after the one before and reads it until it is done', async () => {
    await toSteps();
    await fireEvent.click(screen.getByRole('button', { name: 'Next: FFZ' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Review' }));
    expect(screen.getByText(/1 comes in private/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Start import (6)' }));
    expect(await screen.findByRole('heading', { name: 'Import finished' })).toBeTruthy();
    expect(started).toEqual([
      { provider: 'SEVEN_TV', ids: ['a', 'b', 'c', 'd'] },
      { provider: 'FFZ', ids: ['f1', 'f2'] },
    ]);
    expect(calls('ImportJob').length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('4 imported · 0 left out · 0 failed')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'a' }).getAttribute('href')).toBe('/emotes/E-a');
    expect(screen.getByText(/rename, tag or delete them as usual/)).toBeTruthy();
  });

  it('a running import is picked up when the dialog opens', async () => {
    started.push({ provider: 'FFZ', ids: ['f1', 'f2'] });
    sources = [src('FFZ', 'FFZ', { importable: 2, runningJobId: 'J-FFZ' })];
    render(ImportDialog);
    importFlow.open = true;
    expect(await screen.findByRole('heading', { name: 'Import finished' })).toBeTruthy();
    expect(calls('StartImport').length).toBe(0);
  });

  it('a start refused (import_running) shows why', async () => {
    const { ApiError } = await import('$lib/api');
    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: unknown, v: unknown) => {
      if (op(doc) === 'StartImport') throw new ApiError('An import of yours is still running.', 'import_running');
      return base(doc, v);
    });
    await toSteps();
    await fireEvent.click(screen.getByRole('button', { name: 'Skip all' }));
    await fireEvent.click(screen.getAllByRole('button', { name: 'Include again' })[0]);
    await fireEvent.click(tab(/Summary/));
    await fireEvent.click(screen.getByRole('button', { name: /Start import/ }));
    expect(await screen.findByText('An import of yours is still running.')).toBeTruthy();
  });
});
