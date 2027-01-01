<script lang="ts">
  // Between two blocks: drag it to give one more of the row and the other less. 5 percent at a time, 1
  // with Alt (or Shift and an arrow key); a double click makes the two the same.
  import { evenPair, resize, room, type BoardRow } from './board';
  import type { Editor } from './editor.svelte';

  let { ed, row, at }: { ed: Editor; row: BoardRow; at: number } = $props();
  const r = $derived(room(row, at));
  const shares = $derived(row.blocks.map((b) => b.width).join(' / '));
  const name = (i: number) => ed.nameOf({ block: row.blocks[i].key });
  let held = $state(false);
  let end: (() => void) | null = null;
  $effect(() => () => end?.());

  const save = (next: typeof ed.now, tag?: string) => {
    const now = next.rows.find((x) => x.key === row.key);
    return ed.apply(next, { tag, say: now?.blocks.map((b) => b.width).join(' / ') });
  };
  function press(e: PointerEvent) {
    if (e.button !== 0 || ed.busy || end) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.focus({ preventScroll: true });
    const gaps = [...el.parentElement!.children].filter((c) => c.matches('[role="separator"]')).reduce((n, c) => n + (c as HTMLElement).offsetWidth, 0);
    const full = el.parentElement!.clientWidth - gaps;
    const from = r.now;
    const x = e.clientX;
    held = true;
    const move = (ev: PointerEvent) => {
      if (full > 0) ed.draft = resize(ed.now, row.key, at, from + ((ev.clientX - x) / full) * 100, ev.altKey ? 1 : 5);
    };
    const stop = (keep: boolean) => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', cancel);
      removeEventListener('keydown', key, { capture: true });
      end = null;
      held = false;
      const draft = ed.draft;
      ed.draft = null;
      if (keep && draft) void save(draft);
    };
    const up = () => stop(true);
    const cancel = () => stop(false);
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return;
      ev.preventDefault();
      ev.stopPropagation();
      cancel();
    };
    end = cancel;
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', cancel);
    addEventListener('keydown', key, { capture: true });
  }
  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || held || ed.busy) return;
    const step = e.shiftKey ? 1 : 5;
    const to = ({ ArrowLeft: r.now - step, ArrowRight: r.now + step, Home: r.min, End: r.max } as Record<string, number>)[e.key];
    if (to === undefined) return;
    e.preventDefault();
    void save(resize(ed.now, row.key, at, to), `width:${row.key}:${at}`);
  }
</script>

<!-- A divider that is moved is a control: it takes the focus and the keys (ARIA's window splitter). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="divider" class:held role="separator" tabindex="0" aria-orientation="vertical" aria-label="Width of {name(at)} and {name(at + 1)}" aria-valuenow={r.now} aria-valuemin={r.min} aria-valuemax={r.max} aria-valuetext={shares}
  title="Drag to resize, double click for equal" onpointerdown={press} onkeydown={key} ondblclick={() => void save(evenPair(ed.now, row.key, at))}>
  <span class="grip"></span>
  <output class="read" aria-hidden="true">{shares}</output>
</div>

<style>
  .divider { position: relative; flex: none; display: grid; place-items: center; width: 14px; cursor: col-resize; touch-action: none; border-radius: var(--radius); }
  /* A finger gets more room than there is to see. */
  .divider::after { content: ''; position: absolute; inset: 0 -5px; }
  .grip { width: 4px; height: 36px; border-radius: 2px; background: var(--border-strong); transition: background-color var(--fast), height var(--base) var(--ease); }
  .held .grip, .divider:focus-visible .grip { height: 64px; background: var(--text); }
  .divider:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .read { position: absolute; top: 50%; left: 50%; z-index: 4; translate: -50% -50%; padding: 6px 10px; border-radius: var(--radius); background: var(--text); color: var(--bg); font-size: var(--t-small); font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; opacity: 0; pointer-events: none; transition: opacity var(--fast); }
  .held .read, .divider:focus-visible .read { opacity: 1; }
  @media (hover: hover) { .divider:hover .grip { background: var(--text); } }
</style>
