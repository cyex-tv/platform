// The browse page's workspace (redesign, 2026/11/21): the set rail (groups that fold and stay
// folded per account, a filter past 8 sets, the target picked there, LIVE and how full), the
// tile's + (adds in place with Undo, refuses a full set, removes what the target holds), the tile
// menu's "Add to…" (every set) and "Remove from" rows, the menu for a selection, dragging
// tiles onto a set in the rail, and the tray with what the target holds. The list of sets comes
// without emotes; those of one set are read when it is chosen or added to.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import WorkspaceHarness from '$lib/test/WorkspaceHarness.svelte';
import SetRail from './SetRail.svelte';
import { target } from './target.svelte';
import { emoteNames, closeNames } from '$lib/sets/names.svelte';
import { defaultShut, railKey } from './rail-state';
import { filterGroups, groupSets } from './set-filter';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/search') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn() }));

const ME = { id: 'ME', displayName: 'quietoak', avatar: null };
const NORA = { id: 'NORA', displayName: 'nora_byte', avatar: null };
const pic = (id: string, name: string) => ({ id, name, host: `https://cdn.example/${id}`, animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }] });
const member = (id: string, name: string) => ({ name, zeroWidth: false, addedAt: '2026-11-01T00:00:00Z', emote: { ...pic(id, name), state: 'APPROVED' } });
const set = (id: string, name: string, owner: typeof ME, emotes: ReturnType<typeof member>[] = [], capacity = 1000) => ({
  id, name, kind: 'NORMAL', visibility: 'PUBLIC', capacity, owner, emotes,
});
let n = 0;
let calls: { op: string; setId: string; emoteId: string; name?: string; input?: { name: string } }[] = [];
/** The sets whose emotes were asked for, in order; `names` is the read of the names in all of them. */
let reads: string[] = [];

/** `mine` of your own sets (the first is Main, shown on your channel), plus `theirs` of nora's. */
function answer(mine: number, theirs: string[] = [], over: { mainEmotes?: ReturnType<typeof member>[]; mainCap?: number; extra?: ReturnType<typeof set>[] } = {}) {
  const me = { ...ME };
  const own = Array.from({ length: mine }, (_, i) =>
    i === 0 ? set('S0', 'Main', me, over.mainEmotes ?? [], over.mainCap ?? 1000) : set(`S${i}`, `Mine ${i}`, me),
  ).concat(over.extra ?? []);
  const edited = theirs.map((name, i) => set(`N${i}`, name, NORA, i === 0 ? [member('E2', 'peaPaws')] : []));
  const brief = ({ emotes, ...s }: (typeof own)[number]) => ({ ...s, slotsUsed: emotes.length });
  const names = (s: (typeof own)[number]) => ({ id: s.id, emotes: s.emotes.map((m) => ({ name: m.name, emote: { id: m.emote.id } })) });
  gql.mockImplementation(async (doc: string, vars: { id: string; setId: string; emoteId: string; name?: string; input?: { name: string } }) => {
    if (doc.includes('query MySetMembers')) {
      reads.push('names');
      return { mySets: own.map(names), editorSets: edited.map(names) };
    }
    if (doc.includes('query MySets')) return { mySets: own.map(brief), editorSets: edited.map(brief), editorOf: [{ account: NORA, permissions: ['EMOTES'] }] };
    if (doc.includes('query PublicSet')) {
      reads.push(vars.id);
      return { set: [...own, ...edited].find((s) => s.id === vars.id) ?? null };
    }
    if (doc.includes('query MyChannels'))
      return {
        myChannels: [
          { platform: 'TWITCH', platformChannelId: '1', login: 'quietoak_live', activeSetId: 'S0', allowPersonalEmotes: true, account: me },
          { platform: 'TWITCH', platformChannelId: '2', login: 'nora_live', activeSetId: 'N0', allowPersonalEmotes: true, account: NORA },
        ],
        mySets: [],
      };
    if (doc.includes('mutation AddSetEmote')) {
      calls.push({ op: 'add', ...vars });
      return { addSetEmote: { id: vars.setId } };
    }
    if (doc.includes('mutation RemoveSetEmote')) {
      calls.push({ op: 'remove', ...vars });
      return { removeSetEmote: { id: vars.setId } };
    }
    throw new Error(`unexpected ${doc.slice(0, 40)}`);
  });
}

const emotes = [pic('E1', 'fernYawn'), pic('E2', 'peaPaws'), pic('E3', 'toadLoaf')].map((e) => ({ ...e, owner: { id: 'X', displayName: 'kiwi_rae' } }));
const rows = () => [...document.querySelectorAll<HTMLButtonElement>('.rail .set')];
const rowNamed = (name: string) => rows().find((r) => r.querySelector('bdi')?.textContent === name)!;

beforeEach(() => {
  gql.mockReset();
  localStorage.clear();
  calls = [];
  reads = [];
  toasts.splice(0, toasts.length);
  // A new account each test, so the shared target forgets the last one's sets.
  ME.id = `ME${++n}`;
  session.me = { ...ME } as unknown as typeof session.me;
  session.known = true;
});

async function rail(mine: number, theirs: string[] = [], over = {}) {
  answer(mine, theirs, over);
  render(SetRail);
  await waitFor(() => expect(rows().length).toBeGreaterThan(0));
  await chosenRead();
}
/** The chosen set's emotes are here. */
const chosenRead = () => waitFor(() => expect(target.current?.here).toBe('all'));

describe('set rail', () => {
  it('groups your sets first, then each account you edit for, with LIVE and how full', async () => {
    await rail(2, ['Hype'], { mainEmotes: [member('E1', 'fernYawn')] });
    const heads = screen.getAllByRole('button', { expanded: true }).map((b) => b.textContent?.replace(/\s+/g, ' ').trim());
    expect(heads).toEqual(['Your sets 2', 'nora_byte · editor 1']);
    const main = rowNamed('Main');
    expect(main.textContent).toMatch(/Live/);
    expect(main.textContent).toMatch(/1\/1\.000/);
    // The account you edit for: its channel shows Hype, so Hype is LIVE too.
    expect(rowNamed('Hype').textContent).toMatch(/Live/);
    // Starts on your channel's active set, which is bold with the accent tick (aria-pressed).
    expect(main.getAttribute('aria-pressed')).toBe('true');
  });

  it('gives a set name and a group label their full text as a title, for when they are cut off', async () => {
    await rail(2, ['Hype']);
    expect(rowNamed('Hype').querySelector('.nm')?.getAttribute('title')).toBe('Hype');
    expect(screen.getAllByRole('button', { expanded: true })[0].querySelector('.gl')?.getAttribute('title')).toBe('Your sets');
  });

  it('picks the target with a click, and remembers it on this device', async () => {
    const user = userEvent.setup();
    await rail(3);
    await user.click(rowNamed('Mine 2'));
    expect(target.current?.name).toBe('Mine 2');
    expect(rowNamed('Mine 2').getAttribute('aria-pressed')).toBe('true');
    expect(localStorage.getItem('cyex.browse.target')).toBe('S2');
  });

  it('forgets a target remembered by an old ULID and starts on the default', async () => {
    localStorage.setItem('cyex.browse.target', '01JD8X0000000000000000OLD1');
    await rail(2);
    expect(target.current?.name).toBe('Main');
    expect(localStorage.getItem('cyex.browse.target')).toBeNull();
  });

  it('folds a group, and remembers it per account', async () => {
    const user = userEvent.setup();
    await rail(2, ['Hype', 'Subs']);
    await user.click(screen.getByRole('button', { name: /nora_byte/ }));
    expect(screen.getByRole('button', { name: /nora_byte/ }).getAttribute('aria-expanded')).toBe('false');
    expect(rows().map((r) => r.dataset.set)).toEqual(['S0', 'S1']);
    expect(JSON.parse(localStorage.getItem(railKey(ME.id))!)).toEqual(['NORA']);
  });

  it('opens folded the way it was left', async () => {
    localStorage.setItem(`cyex.browse.rail.ME${n + 1}`, JSON.stringify(['mine']));
    ME.id = `ME${n + 1}`;
    session.me = { ...ME } as unknown as typeof session.me;
    answer(2, ['Hype']);
    render(SetRail);
    await waitFor(() => expect(screen.getByRole('button', { name: /Your sets/ }).getAttribute('aria-expanded')).toBe('false'));
    expect(rows().map((r) => r.dataset.set)).toEqual(['N0']);
  });

  it('has no filter with 8 sets or fewer', async () => {
    await rail(8);
    expect(screen.queryByRole('searchbox', { name: 'Find a set' })).toBeNull();
  });

  it('past 8 sets filters by set, account and channel', async () => {
    const user = userEvent.setup();
    await rail(7, ['Hype', 'Subs only']);
    const find = screen.getByRole('searchbox', { name: 'Find a set' });
    expect(find.getAttribute('placeholder')).toBe('Search');
    await user.type(find, 'subs');
    expect(rows().map((r) => r.dataset.set)).toEqual(['N1']);
    await user.clear(find);
    await user.type(find, 'quietoak_live main');
    expect(rows().map((r) => r.dataset.set)).toEqual(['S0']);
    await user.clear(find);
    await user.type(find, 'zzz');
    expect(screen.getByText('No matching sets.')).toBeTruthy();
    await user.clear(find);
    await user.type(find, 'hype{Enter}');
    expect(target.current?.name).toBe('Hype');
  });

  it('walks with the arrows', async () => {
    const user = userEvent.setup();
    await rail(3);
    screen.getByRole('button', { name: /Your sets/ }).focus();
    await user.keyboard('{ArrowDown}{ArrowDown}');
    expect((document.activeElement as HTMLElement).dataset.set).toBe('S1');
    await user.keyboard('{End}');
    expect((document.activeElement as HTMLElement).dataset.set).toBe('S2');
    await user.keyboard('{Enter}');
    expect(target.current?.id).toBe('S2');
  });
});

describe('rail state', () => {
  const g = (key: string, sets: number) => ({ key, sets: Array(sets).fill(0) });
  it('starts a small rail open and a big one folded but for your sets and the target’s group', () => {
    expect([...defaultShut([g('mine', 3), g('A', 2)], 'mine')]).toEqual([]);
    expect([...defaultShut([g('mine', 10), g('A', 10), g('B', 10)], 'B')]).toEqual(['A']);
    expect([...defaultShut([g('mine', 1), g('A', 1), g('B', 1), g('C', 1), g('D', 1)], 'mine')]).toEqual(['A', 'B', 'C', 'D']);
  });
  it('groups and filters like before', () => {
    const s = (id: string, name: string, mine: boolean, ownerName = 'x', channels: string[] = []) => ({ id, name, ownerId: mine ? 'me' : ownerName, ownerName, mine, channels });
    const groups = groupSets([s('1', 'Café Hype', true, 'me', ['mylive']), s('2', 'a', false, 'zed'), s('3', 'c', false, 'amy')]);
    expect(groups.map((x) => x.label)).toEqual(['Your sets', 'amy', 'zed']);
    expect(filterGroups(groups, 'CAFE mylive')[0].sets.map((x) => x.id)).toEqual(['1']);
  });
});

async function workspace(mine = 2, theirs = ['Hype'], over = {}) {
  answer(mine, theirs, over);
  render(WorkspaceHarness, { items: emotes });
  await waitFor(() => expect(rows().length).toBeGreaterThan(0));
  await chosenRead();
}
const tile = (name: string) => [...document.querySelectorAll<HTMLElement>('li[data-id]')].find((li) => li.textContent?.includes(name))!;
const lastToast = () => toasts.at(-1);
// jsdom has no DataTransfer: a small one that keeps strings by type.
class FakeTransfer {
  #data = new Map<string, string>();
  dropEffect = 'none';
  effectAllowed = 'all';
  get types() {
    return [...this.#data.keys()];
  }
  setData(type: string, value: string) {
    this.#data.set(type, value);
  }
  getData(type: string) {
    return this.#data.get(type) ?? '';
  }
  setDragImage() {}
}

describe('the tile’s +', () => {
  it('adds to the target in place, says so with Undo, and Undo takes it out again', async () => {
    const user = userEvent.setup();
    await workspace();
    await user.click(within(tile('fernYawn')).getByRole('button', { name: 'Add fernYawn to Main' }));
    await waitFor(() => expect(calls).toEqual([{ op: 'add', setId: 'S0', emoteId: 'E1' }]));
    expect(lastToast()?.text).toBe('Added fernYawn to Main.');
    // The tile now says it is active, and its button removes it.
    expect(within(tile('fernYawn')).getByRole('button', { name: 'Remove fernYawn from Main' }).getAttribute('aria-pressed')).toBe('true');
    expect(tile('fernYawn').textContent).toMatch(/active in your set/);
    // The tray lists it, newest first.
    expect(screen.getByRole('list', { name: 'Emotes in Main' }).textContent).toMatch(/fernYawn/);
    lastToast()!.action!.run!();
    await waitFor(() => expect(calls.at(-1)).toEqual({ op: 'remove', setId: 'S0', emoteId: 'E1', name: 'fernYawn' }));
    await waitFor(() => expect(within(tile('fernYawn')).getByRole('button', { name: 'Add fernYawn to Main' })).toBeTruthy());
  });

  it('offers a collision in a full set and keeps the tray in sync', async () => {
    const user = userEvent.setup();
    await workspace(2, [], { mainEmotes: [member('E9', 'fernYawn')], mainCap: 1 });
    await user.click(within(tile('fernYawn')).getByRole('button', { name: 'Add fernYawn to Main' }));
    expect(calls).toEqual([]);
    const req = emoteNames.request!;
    expect(req.start).toBe('fernYawn');
    req.onchange?.({ kind: 'remove', id: 'E9', name: 'fernYawn', stillIn: false });
    req.onchange?.({ kind: 'add', id: 'E1', name: 'fernYawn' });
    expect(target.current?.held.has('E9')).toBe(false);
    expect(target.current?.items.get('fernYawn')?.id).toBe('E1');
    closeNames();
  });

  it('lets the user skip one of several clashes without making a write', async () => {
    await workspace(2, [], { mainEmotes: [member('E9', 'a'), member('E8', 'b')], mainCap: 2 });
    await target.put(target.current!, [pic('E1', 'a'), pic('E2', 'b')]);
    expect(emoteNames.request?.start).toBe('a');
    emoteNames.request?.next?.();
    expect(emoteNames.request?.start).toBe('b');
    expect(emoteNames.request?.next).toBeUndefined();
    expect(calls).toEqual([]);
    closeNames();
  });

  it('stops at the limit on set edits, and says why the rest didn’t go in or out', async () => {
    const e = [pic('E1', 'a'), pic('E2', 'b'), pic('E3', 'c')];
    await workspace(2, [], { mainEmotes: [member('E7', 'x'), member('E8', 'y'), member('E9', 'z')] });
    const base = gql.getMockImplementation()!;
    let left = 1;
    gql.mockImplementation(async (doc: string, vars: unknown) => {
      if (/mutation (Add|Remove)SetEmote/.test(doc) && left-- <= 0) throw new ApiError('Try again in a minute.', 'rate_limited');
      return base(doc, vars);
    });
    const sent = () => gql.mock.calls.filter(([doc]) => /mutation (Add|Remove)SetEmote/.test(doc)).length;
    expect(await target.put(target.current!, e)).toEqual(['E1']);
    expect(sent()).toBe(2);
    expect(lastToast()?.text).toBe('Added 1 to Main. 2 couldn’t be added. Try again in a minute.');

    left = 1;
    expect(await target.take(target.current!, ['E7', 'E8', 'E9'])).toEqual(['E7']);
    expect(sent()).toBe(4);
    expect(toasts.map((t) => t.text)).toContain('Removed 1 from Main.');
    expect(toasts.map((t) => t.text)).toContain('2 couldn’t be removed. Try again in a minute.');
  });

  it('refuses a full set without asking the API', async () => {
    const user = userEvent.setup();
    await workspace(2, [], { mainEmotes: [member('E9', 'other')], mainCap: 1 });
    await user.click(within(tile('fernYawn')).getByRole('button', { name: 'Add fernYawn to Main' }));
    expect(calls).toEqual([]);
    expect(lastToast()?.text).toMatch(/Main is full \(1\/1\)/);
    expect(lastToast()?.error).toBe(true);
  });
});

describe('the tile menu', () => {
  it('lists every set under "Add to…" and adds there', async () => {
    const user = userEvent.setup();
    await workspace(3, ['Hype']);
    await fireEvent.contextMenu(tile('fernYawn').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    const menu = await screen.findByRole('menu');
    await user.click(within(menu).getByRole('menuitem', { name: /Add to…/ }));
    const sets = within(screen.getByRole('menu')).getAllByRole('menuitem').map((i) => i.textContent?.replace(/\s+/g, ' ').trim());
    expect(sets[0]).toMatch(/Add fernYawn to…/);
    expect(sets.slice(1).map((s) => s?.split(' ')[0])).toEqual(['MainLive', 'Mine', 'Mine', 'HypeLive']);
    await user.click(within(screen.getByRole('menu')).getByRole('menuitem', { name: /^Hype/ }));
    await waitFor(() => expect(calls).toEqual([{ op: 'add', setId: 'N0', emoteId: 'E1' }]));
    expect(lastToast()?.text).toBe('Added fernYawn to nora_byte · Hype.');
  });

  it('has one quick remove row, for the active set only; every set sits under "Add to…"', async () => {
    const user = userEvent.setup();
    await workspace(2, ['Hype']);
    // peaPaws is in Main (the active set) and in nora_byte · Hype.
    await fireEvent.contextMenu(tile('peaPaws').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    const menu = await screen.findByRole('menu');
    const rows = within(menu).getAllByRole('menuitem').map((i) => i.textContent?.replace(/\s+/g, ' ').trim() ?? '');
    expect(rows.filter((r) => /^(Add|Remove)\b.* (to|from) /.test(r) && !/Add to…/.test(r))).toHaveLength(1);
    expect(within(menu).queryByRole('menuitem', { name: /nora_byte · Hype/ })).toBeNull();
    expect(within(menu).queryByRole('menuitem', { name: 'Hide for me' })).toBeNull();
    expect(within(menu).queryByRole('menuitem', { name: 'Open' })).toBeNull();
    expect(within(menu).getByRole('menuitem', { name: 'Open in new tab' })).toBeTruthy();
    expect(within(menu).getByRole('menuitem', { name: 'Copy link' })).toBeTruthy();
    await user.click(within(menu).getByRole('menuitem', { name: /Add to…/ }));
    expect(within(screen.getByRole('menu')).getByRole('menuitem', { name: /^Hype/ })).toBeTruthy();
  });

  it('opens "Add to…" with the right arrow and comes back with the left', async () => {
    const user = userEvent.setup();
    await workspace(2, ['Hype']);
    await fireEvent.contextMenu(tile('fernYawn').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    await screen.findByRole('menu');
    const sub = within(screen.getByRole('menu')).getByRole('menuitem', { name: /Add to…/ });
    sub.focus();
    await user.keyboard('{ArrowRight}');
    expect(screen.getByRole('menu').getAttribute('aria-label')).toBe('Add fernYawn to');
    await user.keyboard('{ArrowLeft}');
    expect(screen.getByRole('menu').getAttribute('aria-label')).toBe('fernYawn');
    expect(document.activeElement?.textContent).toMatch(/Add to…/);
  });

  it('acts on every picked emote when a picked tile is right-clicked in Select mode', async () => {
    const user = userEvent.setup();
    await workspace(2, ['Hype']);
    await fireEvent.contextMenu(tile('fernYawn').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    await user.click(within(await screen.findByRole('menu')).getByRole('menuitem', { name: 'Select' }));
    await user.click(tile('toadLoaf').querySelector('.tile')!);
    await fireEvent.contextMenu(tile('toadLoaf').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    const menu = await screen.findByRole('menu');
    expect(menu.getAttribute('aria-label')).toBe('2 emotes');
    await user.click(within(menu).getByRole('menuitem', { name: /Add 2 to Main/ }));
    await waitFor(() => expect(calls.map((c) => c.emoteId)).toEqual(['E1', 'E3']));
    expect(lastToast()?.text).toBe('Added 2 to Main.');
  });
});

describe('what is read of the sets', () => {
  it('asks for the emotes of the chosen set, and of another when it is chosen or added to, once each', async () => {
    const user = userEvent.setup();
    await workspace(3, ['Hype'], { mainEmotes: [member('E1', 'fernYawn')] });
    expect(reads).toEqual(['S0']);
    // How full the others are is known without their emotes.
    expect(rowNamed('Hype').textContent).toMatch(/1\/1\.000/);
    await user.click(rowNamed('Mine 2'));
    await chosenRead();
    await user.click(rowNamed('Main'));
    await chosenRead();
    expect(reads).toEqual(['S0', 'S2']);
    await target.put(target.byId('N0')!, [pic('E3', 'toadLoaf')]);
    await target.put(target.byId('N0')!, [pic('E1', 'fernYawn')]);
    expect(reads).toEqual(['S0', 'S2', 'N0']);
    expect(rowNamed('Hype').textContent).toMatch(/3\/1\.000/);
  });

  it('reads the set your channel shows after another chosen one, for the “active” mark, and no other', async () => {
    localStorage.setItem('cyex.browse.target', 'S1');
    await workspace(3, ['Hype'], { mainEmotes: [member('E1', 'fernYawn')] });
    expect(target.current?.name).toBe('Mine 1');
    await waitFor(() => expect(tile('fernYawn').textContent).toMatch(/active in your set/));
    // Hype is live on a channel you edit, not on yours.
    expect(tile('peaPaws').textContent).not.toMatch(/active in your set/);
    expect(reads).toEqual(['S1', 'S0']);
  });

  it('finds an emote that is already in a set nothing was read of', async () => {
    await workspace(2, ['Hype']);
    expect(await target.put(target.byId('N0')!, [pic('E2', 'peaPaws')])).toEqual([]);
    expect(calls).toEqual([]);
    expect(lastToast()?.text).toBe('peaPaws is already in nora_byte · Hype.');
  });

  it('marks the sets that hold the emote under "Add to…", reading their names only then', async () => {
    const user = userEvent.setup();
    await workspace(2, ['Hype']);
    await fireEvent.contextMenu(tile('peaPaws').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    const menu = await screen.findByRole('menu');
    expect(reads).toEqual(['S0']);
    await user.click(within(menu).getByRole('menuitem', { name: /Add to…/ }));
    expect(await within(screen.getByRole('menu')).findByRole('menuitem', { name: /^Hype.*already holds it/ })).toBeTruthy();
    expect(within(screen.getByRole('menu')).getByRole('menuitem', { name: /^Mine 1/ }).textContent).not.toMatch(/already holds it/);
    expect(reads).toEqual(['S0', 'names']);
  });

  it('says when the names can’t be read, and still adds', async () => {
    const user = userEvent.setup();
    await workspace(2, ['Hype']);
    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: string, vars: unknown) => {
      if (doc.includes('query MySetMembers')) throw new Error('Too much at once.');
      return base(doc, vars);
    });
    await fireEvent.contextMenu(tile('fernYawn').querySelector('.tile')!, { clientX: 40, clientY: 40 });
    await user.click(within(await screen.findByRole('menu')).getByRole('menuitem', { name: /Add to…/ }));
    expect(await screen.findByText('Couldn’t check which sets have it already.')).toBeTruthy();
    await user.click(within(screen.getByRole('menu')).getByRole('menuitem', { name: /^Hype/ }));
    await waitFor(() => expect(calls).toEqual([{ op: 'add', setId: 'N0', emoteId: 'E1' }]));
  });

  it('says when the chosen set’s emotes can’t be read, and reads them again', async () => {
    const user = userEvent.setup();
    answer(2);
    const base = gql.getMockImplementation()!;
    let down = true;
    gql.mockImplementation(async (doc: string, vars: unknown) => {
      if (down && doc.includes('query PublicSet')) throw new Error('Down.');
      return base(doc, vars);
    });
    render(WorkspaceHarness, { items: emotes });
    expect(await screen.findByText(/Couldn’t load its emotes/)).toBeTruthy();
    expect(screen.queryByText(/is empty/)).toBeNull();
    down = false;
    await user.click(screen.getByRole('button', { name: 'Try again' }));
    await chosenRead();
    expect(screen.getByText(/Main is empty/)).toBeTruthy();
  });
});

describe('dragging onto the rail', () => {
  it('adds a dragged tile to the set it is dropped on', async () => {
    await workspace(3);
    const dt = new FakeTransfer() as unknown as DataTransfer;
    await fireEvent.dragStart(tile('toadLoaf').querySelector('.tile')!, { dataTransfer: dt });
    const row = rowNamed('Mine 2');
    await fireEvent.dragOver(row, { dataTransfer: dt });
    expect(row.classList.contains('over')).toBe(true);
    await fireEvent.drop(row, { dataTransfer: dt });
    await waitFor(() => expect(calls).toEqual([{ op: 'add', setId: 'S2', emoteId: 'E3' }]));
    expect(row.textContent).toMatch(/1\/1\.000/);
  });

  it('ignores drags that are not emotes', async () => {
    await workspace(2);
    const dt = new FakeTransfer() as unknown as DataTransfer;
    dt.setData('text/plain', 'hello');
    const row = rowNamed('Mine 1');
    const over = new Event('dragover', { bubbles: true, cancelable: true }) as DragEvent;
    Object.defineProperty(over, 'dataTransfer', { value: dt });
    row.dispatchEvent(over);
    expect(over.defaultPrevented).toBe(false);
  });
});

describe('the tray', () => {
  it('lists what the target holds, newest first, and removes with Undo', async () => {
    const user = userEvent.setup();
    await workspace(2, [], { mainEmotes: [member('E1', 'fernYawn'), { ...member('E3', 'toadLoaf'), addedAt: '2026-11-05T00:00:00Z' }] });
    const list = screen.getByRole('list', { name: 'Emotes in Main' });
    expect([...list.querySelectorAll('a')].map((a) => a.textContent)).toEqual(['toadLoaf', 'fernYawn']);
    await user.click(within(list).getByRole('button', { name: 'Remove toadLoaf from Main' }));
    await waitFor(() => expect(calls).toEqual([{ op: 'remove', setId: 'S0', emoteId: 'E3', name: 'toadLoaf' }]));
    expect([...list.querySelectorAll('a')].map((a) => a.textContent)).toEqual(['fernYawn']);
    expect(lastToast()?.text).toBe('Removed toadLoaf from Main.');
    lastToast()!.action!.run!();
    // Undo puts the same slot back: the emote under the name it had.
    await waitFor(() => expect(calls.at(-1)).toEqual({ op: 'add', setId: 'S0', emoteId: 'E3', input: { name: 'toadLoaf' } }));
  });

  it('counts and removes each name of an emote that is in the set twice, one at a time', async () => {
    const user = userEvent.setup();
    await workspace(2, [], { mainEmotes: [member('E1', 'fernYawn'), { ...member('E1', 'fernYawn'), name: 'sleepy', addedAt: '2026-11-05T00:00:00Z' }] });
    const list = screen.getByRole('list', { name: 'Emotes in Main' });
    expect([...list.querySelectorAll('a')].map((a) => a.textContent)).toEqual(['sleepy', 'fernYawn']);
    expect(target.current?.slots.size).toBe(2);
    await user.click(within(list).getByRole('button', { name: 'Remove sleepy from Main' }));
    await waitFor(() => expect(calls).toEqual([{ op: 'remove', setId: 'S0', emoteId: 'E1', name: 'sleepy' }]));
    // The other name stays, so the emote is still in the set.
    expect([...list.querySelectorAll('a')].map((a) => a.textContent)).toEqual(['fernYawn']);
    expect(target.current?.held.has('E1')).toBe(true);
    expect(target.current?.slots.size).toBe(1);
  });

  it('folds to a strip and opens again', async () => {
    const user = userEvent.setup();
    await workspace();
    await user.click(screen.getByRole('button', { name: 'Hide set' }));
    expect(screen.queryByRole('list', { name: 'Emotes in Main' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Show Main' }));
    expect(screen.getByText(/free slots/)).toBeTruthy();
  });
});
