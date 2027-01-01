// The emote import's screens (ADR 0043): the sign-up prompt's rules, the question before anyone is
// looked up on another platform, the one-screen picker (every
// platform at once, everything new picked, platform boxes, filters, search, name clashes, picking
// by click, range, Space and Ctrl+A), the drag that ends outside, and the progress reads.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { session } from '$lib/tool/session.svelte';
import { installDialogRules } from '$lib/shell/dialogs';
import ImportPrompt from './ImportPrompt.svelte';
import ImportDialog from './ImportDialog.svelte';
import { importFlow, openImport, timing } from './import.svelte';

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
  previews.SEVEN_TV = [
    em('a', { animated: true }),
    em('b'),
    em('c', { private: true, checked: false }),
    em('d', { width: 128, height: 32, personalUse: 'DENIED', personalReason: 'Personal emotes can’t be wider than 3:1.', notes: ['Wider than 3:1.'] }),
    em('old', { alreadyImported: true, checked: false, emoteId: 'E-old' }),
  ];
  // f1 is named like 7TV's "a": a name clash.
  previews.FFZ = [em('f1', { name: 'A', originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval' }), em('f2', { originListing: 'Public on FFZ', originPersonal: 'FFZ has no personal-use approval' })];
  importFlow.open = false;
  importFlow.parts = [];
  importFlow.agreed = false;
  timing.wait = () => Promise.resolve();
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, v: Record<string, any>) => {
    switch (op(doc)) {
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
  session.me = { id: 'ME', importPromptSeen: false, identities: [{ platform: 'TWITCH', displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
});

const calls = (name: string) => gql.mock.calls.filter((c) => op(c[0]) === name);
const dialogOpen = () => document.querySelector('dialog[open]');

const settled = () => new Promise((r) => setTimeout(r, 0));
/** Everything that names the account to another platform. */
const lookups = () => [...calls('ImportSources'), ...calls('ImportPreview')].length;
const QUESTION = 'To look for them, cyex.tv sends your Twitch user ID to 7TV, BTTV and FFZ.';

describe('the sign-up prompt', () => {
  it('asks first: it says what is sent to whom, and looks nobody up', async () => {
    render(ImportPrompt);
    expect(await screen.findByText(QUESTION)).toBeTruthy();
    expect(dialogOpen()).toBeTruthy();
    await settled();
    expect(lookups()).toBe(0);
    // Settled as it opens, not when it is closed: closing the tab on it doesn't bring it back.
    expect(calls('DismissImportPrompt').length).toBe(1);
    expect(session.me!.importPromptSeen).toBe(true);
  });

  it('is named by its heading and described by what happens and who gets which ID', async () => {
    render(ImportPrompt);
    const dialog = await screen.findByRole('dialog', { name: 'Bring your emotes with you' });
    const described = dialog.getAttribute('aria-describedby')!.split(' ').map((id) => document.getElementById(id)!.textContent);
    expect(described).toHaveLength(2);
    expect(described[0]).toContain('Copy them to cyex.tv');
    expect(described[1]).toBe(QUESTION);
    expect(screen.getByText('You can also do it later from your profile')).toBeTruthy();
  });

  it('never shows once dismissed', async () => {
    session.me!.importPromptSeen = true;
    render(ImportPrompt);
    await settled();
    expect(dialogOpen()).toBeNull();
    expect(gql).not.toHaveBeenCalled();
  });

  it('never shows without a Twitch or Kick account to look for', async () => {
    session.me!.identities = [{ platform: 'DISCORD', displayName: 'me' }] as unknown as NonNullable<typeof session.me>['identities'];
    render(ImportPrompt);
    await settled();
    expect(dialogOpen()).toBeNull();
    expect(gql).not.toHaveBeenCalled();
  });

  it('does not open on the admin or the /me task pages, and shows on the next page that allows it', async () => {
    const view = render(ImportPrompt, { path: '/admin/review' });
    await settled();
    expect(dialogOpen()).toBeNull();
    await view.rerender({ path: '/me/settings' });
    await settled();
    expect(dialogOpen()).toBeNull();
    await view.rerender({ path: '/search' });
    await waitFor(() => expect(dialogOpen()?.textContent).toContain(QUESTION));
  });

  it('waits while another dialog is open and asks again on the next page', async () => {
    const other = document.createElement('dialog');
    other.setAttribute('open', '');
    document.body.append(other);
    const view = render(ImportPrompt, { path: '/' });
    await settled();
    expect(document.querySelectorAll('dialog[open]').length).toBe(1); // only the other one
    expect(calls('DismissImportPrompt').length).toBe(0);
    other.remove();
    await view.rerender({ path: '/emotes/x' });
    await waitFor(() => expect(dialogOpen()?.textContent).toContain(QUESTION));
  });

  it('Look for my emotes opens the import, which then looks at once', async () => {
    render(ImportPrompt);
    render(ImportDialog);
    await fireEvent.click(await screen.findByRole('button', { name: 'Look for my emotes' }));
    expect(importFlow.open).toBe(true);
    expect(await screen.findByRole('list', { name: 'Your emotes on 7TV' })).toBeTruthy();
    expect(calls('DismissImportPrompt').length).toBe(1);
  });

  it('Not now looks nobody up', async () => {
    render(ImportPrompt);
    await fireEvent.click(await screen.findByRole('button', { name: 'Not now' }));
    await settled();
    expect(importFlow.open).toBe(false);
    expect(dialogOpen()).toBeNull();
    expect(lookups()).toBe(0);
    expect(calls('DismissImportPrompt').length).toBe(1);
  });
});

describe('the import, opened by hand', () => {
  it('asks before it looks anyone up, once per page load', async () => {
    render(ImportDialog);
    openImport();
    expect(await screen.findByText(new RegExp(QUESTION.replace(/\./g, '\\.')))).toBeTruthy();
    // Closed without an answer: the same question the next time.
    await fireEvent.click(screen.getAllByRole('button', { name: 'Close' })[0]);
    openImport();
    const yes = await screen.findByRole('button', { name: 'Look for my emotes' });
    await settled();
    expect(lookups()).toBe(0);
    await fireEvent.click(yes);
    expect(await screen.findByRole('list', { name: 'Your emotes on 7TV' })).toBeTruthy();
    expect(calls('ImportSources').length).toBe(1);
  });

  it('says why no platform can be used when there is nobody to look for', async () => {
    session.me!.identities = [{ platform: 'DISCORD', displayName: 'me' }] as unknown as NonNullable<typeof session.me>['identities'];
    sources = [src('BTTV', 'BTTV', { available: false, reason: 'NOT_LINKED', message: 'Link your Twitch account to import from BTTV.' })];
    render(ImportDialog);
    openImport();
    expect(await screen.findByText(/Link your Twitch account to import from BTTV/)).toBeTruthy();
  });
});

/** Opens the dialog and waits until both platforms are loaded. */
async function openFlow() {
  render(ImportDialog);
  openImport(true);
  await screen.findByRole('list', { name: 'Your emotes on 7TV' });
  return screen.findByRole('list', { name: 'Your emotes on FFZ' });
}
const importBtn = () => screen.getByRole('button', { name: /^Import( \d+ emotes?)?$/ }) as HTMLButtonElement;
const box = (name: string) => screen.getByRole('checkbox', { name: new RegExp(`^${name}\\b`) });
const checked = (list?: HTMLElement) =>
  (list ? within(list) : screen).getAllByRole('checkbox').filter((c) => c.closest('li[data-id]') && c.getAttribute('aria-checked') === 'true').map((c) => c.closest('li')!.dataset.id);
const filter = (name: RegExp) => screen.getByRole('button', { name });
const sevenTv = () => screen.getByRole('list', { name: 'Your emotes on 7TV' });

describe('one screen', () => {
  it('opens straight on every platform’s emotes, everything new picked, private ones too', async () => {
    await openFlow();
    expect(checked()).toEqual(['a', 'b', 'c', 'd', 'f1', 'f2']);
    expect(importBtn().textContent).toBe('Import 6 emotes');
    expect(screen.getByText('6 emotes picked from 7TV and FFZ')).toBeTruthy();
    // What it comes in as, over both platforms.
    expect(screen.getByText('1 comes in private, only for you.')).toBeTruthy();
    // Imported before: not shown until Everything.
    expect(within(sevenTv()).queryByText(/Already imported/)).toBeNull();
    await fireEvent.click(filter(/^Everything/));
    expect(within(sevenTv()).getByText(/Already imported/)).toBeTruthy();
    expect(within(sevenTv()).queryByRole('checkbox', { name: /^old/ })).toBeNull();
  });

  it('lists the platforms with counts; the ones that can’t be used say why', async () => {
    await openFlow();
    expect(screen.getByRole('checkbox', { name: 'Import from 7TV' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('checkbox', { name: 'Import from FFZ' })).toBeTruthy();
    expect(screen.queryByRole('checkbox', { name: 'Import from BTTV' })).toBeNull();
    expect(screen.getByRole('button', { name: /^7TV 4\/4$/ })).toBeTruthy();
    expect(screen.getByText(/Link your Twitch account to import from BTTV/)).toBeTruthy();
  });

  it('a platform’s box leaves it out and brings it back; its row shows only it', async () => {
    await openFlow();
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Import from 7TV' }));
    expect(importBtn().textContent).toBe('Import 2 emotes');
    expect(screen.getByRole('checkbox', { name: 'Import from 7TV' }).getAttribute('aria-checked')).toBe('false');
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Import from 7TV' }));
    expect(importBtn().textContent).toBe('Import 6 emotes');
    await fireEvent.click(box('b'));
    expect(screen.getByRole('checkbox', { name: 'Import from 7TV' }).getAttribute('aria-checked')).toBe('mixed');
    await fireEvent.click(screen.getByRole('button', { name: /^7TV 3\/4$/ }));
    expect(screen.queryByRole('list', { name: 'Your emotes on FFZ' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: /^All platforms/ }));
    expect(screen.getByRole('list', { name: 'Your emotes on FFZ' })).toBeTruthy();
  });

  it('with nothing importable, it says so and has no Import', async () => {
    sources = [src('SEVEN_TV', '7TV', { alreadyImported: 2 })];
    render(ImportDialog);
    openImport(true);
    expect(await screen.findByText('Nothing to import')).toBeTruthy();
    expect(screen.getByText(/Everything you uploaded on 7TV is here already/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Import/ })).toBeNull();
  });

  it('a failed load can be tried again', async () => {
    const { ApiError } = await import('$lib/api');
    gql.mockImplementationOnce(async () => {
      throw new ApiError('We couldn’t reach 7TV.', 'import_unavailable');
    });
    render(ImportDialog);
    openImport(true);
    expect(await screen.findByText('Couldn’t reach it')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('list', { name: 'Your emotes on 7TV' })).toBeTruthy();
  });

  it('one platform that doesn’t answer leaves the others importable', async () => {
    const { ApiError } = await import('$lib/api');
    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: unknown, v: Record<string, any>) => {
      if (op(doc) === 'ImportPreview' && v.provider === 'FFZ') throw new ApiError('We couldn’t reach FFZ.', 'import_unavailable');
      return base(doc, v);
    });
    render(ImportDialog);
    openImport(true);
    await screen.findByRole('list', { name: 'Your emotes on 7TV' });
    expect(await screen.findByText('We couldn’t reach FFZ.')).toBeTruthy();
    expect(importBtn().textContent).toBe('Import 4 emotes');
  });
});

describe('picking', () => {
  it('click toggles, Shift+click picks a range, Select none and Select all', async () => {
    await openFlow();
    const list = sevenTv();
    const sec = list.closest('section')!;
    await fireEvent.click(within(sec).getByRole('button', { name: 'Select none' }));
    expect(checked(list)).toEqual([]);
    await fireEvent.click(box('a'));
    await fireEvent.click(box('d'), { shiftKey: true });
    expect(checked(list)).toEqual(['a', 'b', 'c', 'd']);
    await fireEvent.click(box('b'));
    expect(checked(list)).toEqual(['a', 'c', 'd']);
    await fireEvent.click(within(sec).getByRole('button', { name: 'Select none' }));
    await fireEvent.click(within(sec).getByRole('button', { name: 'Select all' }));
    expect(checked(list)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('Space toggles the focused one; Ctrl+A picks every emote shown', async () => {
    await openFlow();
    await fireEvent.keyDown(box('a'), { key: ' ' });
    await fireEvent.keyDown(box('f2'), { key: ' ' });
    expect(checked()).toEqual(['b', 'c', 'd', 'f1']);
    await fireEvent.keyDown(sevenTv(), { key: 'a', ctrlKey: true });
    expect(checked()).toEqual(['a', 'b', 'c', 'd', 'f1', 'f2']);
  });

  it('search narrows by name; Esc clears it without closing', async () => {
    await openFlow();
    const search = screen.getByRole('searchbox', { name: /Search your emotes/ });
    await fireEvent.input(search, { target: { value: 'F' } });
    expect(screen.queryByRole('list', { name: 'Your emotes on 7TV' })).toBeNull();
    expect(within(screen.getByRole('list', { name: 'Your emotes on FFZ' })).getAllByRole('checkbox')).toHaveLength(1); // f2 (f1 is named A)
    // Ctrl+A in the search box is the text's, not the grid's.
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Import from FFZ' }));
    await fireEvent.keyDown(search, { key: 'a', ctrlKey: true });
    expect(checked()).toEqual([]);
    await fireEvent.keyDown(search, { key: 'Escape' });
    expect((search as HTMLInputElement).value).toBe('');
    expect(importFlow.open).toBe(true);
    await fireEvent.input(search, { target: { value: 'zzz' } });
    expect(screen.getByText('Nothing matches “zzz”')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Show everything new' }));
    expect(sevenTv()).toBeTruthy();
  });

  it('quick filters: animated, wide, private, picked', async () => {
    await openFlow();
    await fireEvent.click(filter(/^Animated 1$/));
    expect(within(sevenTv()).getAllByRole('checkbox').map((c) => c.closest('li')!.dataset.id)).toEqual(['a']);
    await fireEvent.click(filter(/^Wide 1$/));
    expect(within(sevenTv()).getAllByRole('checkbox').map((c) => c.closest('li')!.dataset.id)).toEqual(['d']);
    await fireEvent.click(filter(/^Private 1$/));
    expect(within(sevenTv()).getAllByRole('checkbox').map((c) => c.closest('li')!.dataset.id)).toEqual(['c']);
    await fireEvent.click(box('c'));
    expect(within(sevenTv()).getAllByRole('checkbox')).toHaveLength(1); // still shown, now unpicked
    await fireEvent.click(filter(/^Picked 5$/));
    expect(checked()).toEqual(['a', 'b', 'd', 'f1', 'f2']);
  });

  it('name clashes are marked, and Keep one of each unpicks the later one', async () => {
    await openFlow();
    expect(screen.getAllByText(', name taken twice').length).toBe(2);
    await fireEvent.click(filter(/^Name clashes 2$/));
    expect(checked()).toEqual(['a', 'f1']);
    await fireEvent.click(screen.getByRole('button', { name: /Keep one of each \(unpick 1\)/ }));
    expect(checked()).toEqual(['a']);
    expect(importBtn().textContent).toBe('Import 5 emotes');
  });

  it('the list shows what the platform said and what it gets here', async () => {
    await openFlow();
    await fireEvent.click(screen.getByRole('button', { name: /^7TV 4\/4$/ }));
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

describe('the dialog and the drag', () => {
  let undo: () => void;
  beforeEach(() => {
    undo = installDialogRules();
  });
  afterEach(() => undo());

  it('a press in the grid let go outside keeps it open; a click outside closes it', async () => {
    await openFlow();
    const d = document.querySelector('dialog')!;
    d.getBoundingClientRect = () => ({ left: 100, top: 100, right: 900, bottom: 700, width: 800, height: 600, x: 100, y: 100, toJSON: () => ({}) });
    const li = box('a').closest('li')!;
    li.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 150, clientY: 150 }));
    d.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: 20, clientY: 20, detail: 1 }));
    expect(importFlow.open).toBe(true);
    expect(dialogOpen()).toBeTruthy();
    d.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 20, clientY: 20 }));
    d.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: 20, clientY: 20, detail: 1 }));
    expect(importFlow.open).toBe(false);
  });
});

describe('progress', () => {
  it('starts each platform after the one before, reads it until done, and shows what came in', async () => {
    await openFlow();
    await fireEvent.click(importBtn());
    expect(await screen.findByRole('heading', { name: 'Import finished' })).toBeTruthy();
    expect(started).toEqual([
      { provider: 'SEVEN_TV', ids: ['a', 'b', 'c', 'd'] },
      { provider: 'FFZ', ids: ['f1', 'f2'] },
    ]);
    expect(calls('ImportJob').length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('4 imported · 0 left out · 0 failed')).toBeTruthy();
    expect(screen.getByText(/6 emotes imported\./)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'a' }).getAttribute('href')).toBe('/emotes/E-a');
    expect(screen.getByRole('link', { name: 'Open your uploads' }).getAttribute('href')).toBe('/me');
    expect(screen.getByText(/rename, tag or delete them as usual/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Import more' })).toBeTruthy();
  });

  it('sends only what is still picked: an unpicked emote, a private one or a whole platform stays out', async () => {
    await openFlow();
    await fireEvent.click(box('b'));
    await fireEvent.click(box('c'));
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Import from FFZ' }));
    // A filter or a search in between doesn't bring them back.
    await fireEvent.click(filter(/^Everything/));
    await fireEvent.click(filter(/^Not here yet/));
    expect(importBtn().textContent).toBe('Import 2 emotes');
    await fireEvent.click(importBtn());
    expect(await screen.findByRole('heading', { name: 'Import finished' })).toBeTruthy();
    expect(started).toEqual([{ provider: 'SEVEN_TV', ids: ['a', 'd'] }]);
  });

  it('what didn’t come in is listed first, with the reason', async () => {
    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: unknown, v: Record<string, any>) => {
      const out = await base(doc, v);
      if (op(doc) === 'ImportJob' && out.importJob.state === 'DONE' && out.importJob.provider === 'FFZ') {
        out.importJob.items[1] = { externalId: 'f2', name: 'f2', outcome: 'FAILED', reason: 'The picture couldn’t be downloaded from FFZ.', emoteId: null };
        out.importJob.imported = 1;
        out.importJob.failed = 1;
      }
      return out;
    });
    await openFlow();
    await fireEvent.click(importBtn());
    await screen.findByRole('heading', { name: 'Import finished' });
    const look = screen.getByRole('heading', { name: 'Needs a look' }).closest('section')!;
    expect(within(look).getByText('The picture couldn’t be downloaded from FFZ.')).toBeTruthy();
    expect(within(look).getByText('Failed')).toBeTruthy();
    expect(screen.getByText(/5 emotes imported, 1 failed\./)).toBeTruthy();
  });

  it('a running import is picked up when the dialog opens', async () => {
    started.push({ provider: 'FFZ', ids: ['f1', 'f2'] });
    sources = [src('FFZ', 'FFZ', { importable: 2, runningJobId: 'J-FFZ' })];
    render(ImportDialog);
    openImport(true);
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
    await openFlow();
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Import from FFZ' }));
    await fireEvent.click(importBtn());
    expect(await screen.findByText('An import of yours is still running.')).toBeTruthy();
  });
});
