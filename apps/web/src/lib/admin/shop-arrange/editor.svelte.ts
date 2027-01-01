// The state of the page that arranges the shop: the board with its undo steps, what is saved, and the
// one way a change is made (`apply`), which also says it, keeps the focus on what moved and lets
// panels glide to their new place. The rules are in board.ts and moves.ts.
import { tick } from 'svelte';
import { clean } from '$lib/format';
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
import { sortItems } from '$lib/shop/shop';
import type { Layout } from '$lib/shop/layout';
import { kindsOf, type KindOf } from '../shop-layout';
import { attempt, blockBy, boardOf, fitTo, hasEmpty, idsIn, looksAs, payloadOf, savedAs, type Board, type Thing } from './board';
import { boxes, glide, type Boxes } from './glide';
import { begin, mapped, push, redo, undo, type History } from './history';
import { whereText, type Move } from './moves';

export type Item = ShopItemFieldsFragment;
type How = { say?: string; tag?: string; focus?: Thing | (() => HTMLElement | null | undefined); glide?: boolean; from?: Boxes };
const EMPTY: Board = { rest: 'SHELVES', rows: [], restIds: [] };

export class Editor {
  items = $state.raw<ReadonlyMap<string, Item>>(new Map());
  #history = $state.raw<History<Board>>(begin(EMPTY));
  #saved = $state.raw<Board>(EMPTY);
  /** What a divider shows while it is dragged; one undo step once it is let go. */
  draft = $state.raw<Board | null>(null);
  /** What is being dragged now. */
  lifted = $state.raw<Thing | null>(null);
  busy = $state(false);
  said = $state('');
  /** Phones: the blocks of a row stand under each other. */
  stacked = $state(false);
  version = 0;
  kindOf: KindOf = () => '';
  root: HTMLElement | undefined;

  readonly board = $derived(this.draft ?? this.#history.now);
  readonly dirty = $derived(savedAs(this.#history.now) !== savedAs(this.#saved));
  /** Anything to discard: empty places count too, though they aren't saved. */
  readonly touched = $derived(looksAs(this.#history.now) !== looksAs(this.#saved));
  readonly empty = $derived(hasEmpty(this.board));
  readonly canUndo = $derived(this.#history.past.length > 0);
  readonly canRedo = $derived(this.#history.future.length > 0);

  /** The board without a divider's draft. */
  get now(): Board {
    return this.#history.now;
  }
  /** The saved shop. `keep`: what was arranged here stays one Undo away. */
  load(items: readonly Item[], layout: Layout | null, keep = false) {
    const list = sortItems(items, 'featured').filter((i) => !i.deleted);
    const ids = list.map((i) => i.id);
    this.items = new Map(list.map((i) => [i.id, i]));
    this.kindOf = kindsOf(list);
    this.version = layout?.version ?? 0;
    const board = boardOf(layout, list, this.kindOf);
    this.#saved = board;
    this.#history = keep ? push(mapped(this.#history, (b) => fitTo(b, ids, this.kindOf)), board) : begin(board);
  }
  payload = () => payloadOf(this.#history.now, this.version);
  /** What was sent is what is saved now; later changes stay changes. */
  markSaved(sent: Board, version: number) {
    this.#saved = sent;
    this.version = version;
  }

  name(id: string | null): string {
    return clean(this.items.get(id ?? '')?.name ?? '') || 'Empty place';
  }
  nameOf(what: Thing): string {
    if ('item' in what) return this.name(what.item);
    if ('row' in what) return `Row ${this.board.rows.findIndex((r) => r.key === what.row) + 1}`;
    const cells = blockBy(this.board, what.block)?.cells ?? [];
    return cells.length === 1 ? this.name(cells[0]) : `Group of ${cells.length}`;
  }
  /** The items in something, for its picture while it is dragged. */
  idsOf(what: Thing): string[] {
    if ('item' in what) return [what.item];
    const blocks = 'block' in what ? [blockBy(this.board, what.block)] : this.board.rows.find((r) => r.key === what.row)?.blocks;
    return blocks?.flatMap((b) => idsIn(b?.cells ?? [])) ?? [];
  }

  async apply(next: Board, how: How = {}): Promise<boolean> {
    this.draft = null;
    if (this.busy || next === this.#history.now) return false;
    const was = how.glide && this.root ? boxes(this.root) : null;
    this.#history = push(this.#history, next, how.tag ?? null);
    if (how.say) this.said = how.say;
    await tick();
    if (how.focus) this.focus(how.focus);
    if (this.root && was) glide(this.root, new Map([...was, ...(how.from ?? [])]), how.from);
    return true;
  }
  /** A move from a menu or a key. Keys don't glide: they are pressed in a row. */
  make(m: Move, byKey = false) {
    const name = this.nameOf(m.what);
    const next = attempt(this.#history.now, m.what, m.to, this.kindOf).board;
    return this.apply(next, { say: whereText(next, m.what, name, this.kindOf), focus: m.what, glide: !byKey });
  }
  focus(on: NonNullable<How['focus']>) {
    const part = typeof on === 'function' ? '' : 'item' in on ? `[data-item="${CSS.escape(on.item)}"]` : 'block' in on ? `[data-block="${CSS.escape(on.block)}"]` : `[data-row="${CSS.escape(on.row)}"]`;
    const el = typeof on === 'function' ? on() : this.root?.querySelector<HTMLElement>(`${part} [data-face]`);
    el?.focus({ preventScroll: true });
    el?.scrollIntoView?.({ block: 'nearest' });
  }
  #step(h: History<Board>, say: string) {
    if (this.busy || this.lifted || this.draft || h === this.#history) return;
    const was = this.root ? boxes(this.root) : null;
    this.#history = h;
    this.said = say;
    void tick().then(() => this.root && was && glide(this.root, was));
  }
  undo = () => this.#step(undo(this.#history), 'Undone.');
  redo = () => this.#step(redo(this.#history), 'Redone.');
  /** Back to what is saved; an undo step like any other. */
  discard = () => void this.apply(this.#saved, { say: 'Back to what is saved.', glide: true });
}
