<script lang="ts">
  // One option in the cosmetics picker: None, a badge, a paint or a name font (ADR 0052, 0094). It is a radio, and
  // what a click on it does depends on who is looking (clickIntent in $lib/cosmetics/preview):
  //   - your own: it is worn at once, as it always was;
  //   - another account you edit with PROFILE: the tile itself asks first: it fills, and "Set"
  //     and a cross stand at its end (screen readers also hear whose), so nobody changes it by accident;
  //   - a locked one (it can't be worn until the subscription runs): the preview, never a change.
  // This picker is only shown to whoever can change the cosmetics (the owner or an editor), so
  // there is no preview button: a press and hold (450 ms, see hold.ts) opens the preview, and so
  // does Shift+Enter on the focused tile. A locked tile has nothing else to do, so a plain click
  // opens it there, and the tile itself is a focusable button (Enter or Space) since its radio is
  // disabled. With the question open or not, the arrow keys never change someone else's
  // cosmetics: they only move between the tiles there.
  import Icon from '$lib/components/Icon.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import CosmeticPreview from '$lib/cosmetics/CosmeticPreview.svelte';
  import { holdToPreview } from '$lib/cosmetics/hold';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clickIntent, equipQuestion } from '$lib/cosmetics/preview';
  import type { Badge, NameFont, Paint } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import { tick } from 'svelte';

  type Props = {
    kind: 'badge' | 'paint' | 'font';
    /** The badge, paint or font; null is the None tile. */
    item: Badge | Paint | NameFont | null;
    /** Whose cosmetics these are (the owner's display name). */
    owner: string;
    /** Your own profile. */
    mine: boolean;
    /** Worn now. */
    on: boolean;
    locked: boolean;
    /** A pick is being saved: the tiles ignore input, and keep their focus. */
    busy: boolean;
    /** The name a paint tile is drawn on (a paint's own name, or the account's). */
    sample?: string;
    /** The paint a font tile's name wears. */
    paint?: Paint | null;
    /** Whose name a font tile shows: without a paint it takes their role colour, else the text colour. */
    accountId?: string | null;
    /** The note under a locked tile's name. */
    why: string;
    onchoose: (id: string | null) => void;
  };
  let { kind, item, owner, mine, on, locked, busy, sample, paint = null, accountId = null, why, onchoose }: Props = $props();

  const group = $derived(kind);
  const intent = $derived(clickIntent({ mine, editor: !mine, locked }));
  const asks = $derived(intent === 'confirm');
  // What our pages call it: a badge without its "cyex.tv" (ADR 0109).
  const shown = $derived(item ? (kind === 'badge' ? badgeName(item) : item.name) : '');
  const label = $derived(item ? clean(shown) : 'None');

  let pv = $state(false);
  let input = $state<HTMLInputElement>();
  let root = $state<HTMLElement>();
  let yes = $state<HTMLButtonElement>();
  let asking = $state(false);

  /** Only the attachment of a trigger's props: the tile anchors the panel, the clicks stay ours. */
  const anchor = (props: Record<string | symbol, unknown> | null) =>
    props ? Object.fromEntries(Object.getOwnPropertySymbols(props).map((s) => [s, props[s]])) : {};

  function preview() {
    if (!item) return;
    (locked ? undefined : input)?.focus({ preventScroll: true });
    pv = true;
  }
  function click(e: MouseEvent) {
    if (intent === 'equip') {
      if (busy) e.preventDefault(); // the radio's own change does it; while a pick saves it waits
      return;
    }
    e.preventDefault();
    if (busy) return;
    if (intent === 'preview') preview();
    else void ask();
  }
  async function ask() {
    if (on) return;
    asking = true;
    await tick();
    yes?.focus({ preventScroll: true });
  }
  /** Closes the question, with the focus back on the tile. */
  function answer(set: boolean) {
    asking = false;
    input?.focus({ preventScroll: true });
    if (set) onchoose(item?.id ?? null);
  }
  function askKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    answer(false);
  }
  /** A click or the focus going elsewhere is a no, too. */
  function leave(to: EventTarget | null) {
    if (asking && to && !root?.contains(to as Node)) asking = false;
  }
  /** The radio's change: ignored while a pick saves (and put back), so the pick can't be doubled. */
  function change() {
    if (busy) {
      if (input) input.checked = on;
      return;
    }
    onchoose(item?.id ?? null);
  }
  /** A locked tile's own keys: its radio is disabled, so the tile is the button. */
  function lockedKey(e: KeyboardEvent) {
    if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
    e.preventDefault();
    if (!busy) preview();
  }
  function keydown(e: KeyboardEvent) {
    if (busy && !asks && /^Arrow(Up|Down|Left|Right)$/.test(e.key)) {
      // The tiles wait, but focus stays where it is (a disabled radio would drop it to the page).
      e.preventDefault();
    } else if (e.key === 'Enter' && e.shiftKey && item) {
      e.preventDefault();
      pv = true;
    } else if (asks && e.key === 'Enter') {
      e.preventDefault();
      if (!busy) void ask();
    } else if (asks && /^Arrow(Up|Down|Left|Right)$/.test(e.key)) {
      // A radio group would pick the next one: here that would change their cosmetics unasked.
      e.preventDefault();
      const all = [...(input?.closest('[role="radiogroup"]')?.querySelectorAll<HTMLInputElement>('input[type="radio"]:not(:disabled)') ?? [])];
      const at = all.indexOf(input!);
      const step = e.key === 'ArrowUp' || e.key === 'ArrowLeft' ? -1 : 1;
      all[(at + step + all.length) % all.length]?.focus();
    }
  }
  const question = $derived(equipQuestion(owner, kind, item ? shown : null));
  const word = $derived(`${item ? 'Set' : 'Remove'} ${kind}`);
</script>

<svelte:document onpointerdown={(e) => leave(e.target)} />

{#snippet tile(pp: Record<string | symbol, unknown> | null)}
  <!-- A locked tile is a button (role set only then); its radio is disabled. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="opt {kind}"
    class:on
    class:locked
    class:asking
    bind:this={root}
    onfocusout={(e) => leave(e.relatedTarget)}
    {@attach item ? holdToPreview(preview) : undefined}
    role={locked ? 'button' : undefined}
    tabindex={locked ? 0 : undefined}
    aria-label={locked ? `${label}, ${why.toLowerCase()}. Opens a preview.` : undefined}
    aria-haspopup={locked ? 'dialog' : undefined}
    aria-expanded={locked ? pv : undefined}
    onkeydown={locked ? lockedKey : undefined}
    {...locked ? anchor(pp) : {}}
  >
    <!-- The keys are the radio's (keydown below); this catches the pointer, including on a locked tile whose radio is disabled. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <label class="main" onclick={click} title={locked ? `${why}: ${mine ? 'you own it, and can show it again once you subscribe.' : 'they keep it, and it shows again once they subscribe.'}` : undefined}>
      <input
        bind:this={input}
        type="radio"
        name={group}
        disabled={locked}
        aria-disabled={busy || undefined}
        checked={on}
        onchange={change}
        onkeydown={keydown}
        aria-label={locked ? `${label}, ${why.toLowerCase()}` : item ? label : undefined}
        aria-describedby={locked ? 'cos-locked' : undefined}
        aria-keyshortcuts={item ? 'Shift+Enter' : undefined}
        {...locked ? {} : anchor(pp)}
      />
      <span class="dot" aria-hidden="true"></span>
      {#if !item}
        {#if kind === 'badge'}<span class="nil"><Icon name="ban" size={20} /></span>{:else}<Icon name="ban" size={18} />{/if}<span class="lb">None</span>
      {:else if kind === 'badge'}
        <BadgeIcon badge={item as Badge} size={32} />
        <span class="lb"><bdi title={clean(shown)}>{clean(shown)}</bdi>{#if locked}<span class="why"><Icon name="lock" size={12} />{why}</span>{/if}</span>
      {:else if kind === 'font'}
        <span class="lb paint" aria-hidden="true">
          <span class="face"><PaintedName name={sample ?? item.name} {accountId} {paint} badge={null} font={item.id} /></span>
          <span class="why">{#if locked}<Icon name="lock" size={12} />{/if}{clean(item.name)}</span>
        </span>
      {:else}
        <span class="lb paint" aria-hidden="true">
          <PaintedName name={sample ?? item.name} paint={item as Paint} />
          {#if locked}<span class="why"><Icon name="lock" size={12} />{why}</span>{/if}
        </span>
      {/if}
    </label>
    {#if asking}
      <div class="ask" role="alertdialog" aria-label={question} tabindex="-1" onkeydown={askKey}>
        <button class="ui-btn small primary" type="button" aria-label={word} bind:this={yes} onclick={() => answer(true)}>{item ? 'Set' : 'Remove'}</button>
        <button class="ui-btn small ghost no" type="button" aria-label="Cancel" title="Cancel" onclick={() => answer(false)}><Icon name="x" size={14} /></button>
      </div>
    {/if}
  </div>
{/snippet}

<div class="cell">
  {#if item}
    <CosmeticPreview {kind} paint={kind === 'paint' ? (item as Paint) : kind === 'font' ? paint : null} font={kind === 'font' ? (item as NameFont) : null} badge={kind === 'badge' ? (item as Badge) : null} name={owner}
      {accountId} {locked} bind:open={pv} align="end">
      {#snippet trigger(pp)}{@render tile(pp)}{/snippet}
    </CosmeticPreview>
  {:else}
    {@render tile(null)}
  {/if}
</div>

<style>
  .cell { display: flex; min-width: 0; }
  .cell :global(.pop-root) { display: flex; flex: 1; min-width: 0; }
  .opt { position: relative; flex: 1; display: flex; align-items: center; min-width: 0; border-radius: var(--radius); color: var(--muted); font-size: var(--t-small); font-weight: 500;
    transition: background-color var(--fast), color var(--fast);
    /* The hold is ours on touch: no callout, no text selection, no tap flash. Only on the tile's controls, never on text elsewhere. */
    -webkit-touch-callout: none; -webkit-user-select: none; user-select: none; -webkit-tap-highlight-color: transparent; }
  .main { position: relative; flex: 1; display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 44px; padding: 4px 10px; cursor: pointer; border-radius: var(--radius); }
  /* The radio covers the whole tile, invisible: it is what the panel and the question point at, and where focus is. */
  .main input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: inherit; }
  .main > :global(svg) { flex: none; color: var(--dim); }
  .dot { flex: none; width: 16px; height: 16px; border-radius: 50%; border: 1.5px solid var(--field-border); display: grid; place-items: center; }
  .on { color: var(--text); font-weight: 700; }
  .on .dot { border-color: var(--accent-text); }
  .on .dot::after { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--accent-text); }
  .opt:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  /* The question: the tile fills, its answers stand over its end. Nothing moves or changes size. */
  .asking { --fill: var(--surface-hover); background: var(--fill); color: var(--text); }
  .ask { position: absolute; inset-block: 0; inset-inline-end: 0; display: flex; align-items: center; gap: 2px; padding-inline: 28px 6px; border-radius: var(--radius); outline: none;
    background: linear-gradient(to right, transparent, var(--fill) 24px); }
  .ask { animation: ask var(--fast) ease-out; }
  @keyframes ask { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .ask { animation: none; } }
  .ask .no { width: var(--ctl-s, 32px); padding: 0; }
  .lb { display: grid; min-width: 0; line-height: 1.3; }
  /* Long names take a second line instead of being cut (Subscriber - 1 Year 3 Months). */
  .lb > bdi { overflow: hidden; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .paint { font-size: var(--t-ui); }
  .font .main { min-height: 52px; }
  /* Badges are looked at, not read: a tall tile with a picture big enough to tell the months apart. */
  .badge .main { min-height: 50px; gap: 12px; }
  .nil { flex: none; display: grid; place-items: center; width: 32px; height: 32px; color: var(--dim); }
  .font .paint { gap: 4px; }
  /* One size and one line for all: the files already make the letters equally tall, on the same baseline (ADR 0094). */
  .face { display: block; min-width: 0; height: 22px; line-height: 22px; }
  /* A locked tile's note takes the second line, so a row of tiles stays as tall as its one-line neighbours. */
  .locked .lb > bdi { -webkit-line-clamp: 1; line-clamp: 1; }
  .locked .main { cursor: not-allowed; }
  /* A disabled radio swallows its clicks in some browsers: let a click on a locked tile reach the label, which opens the preview. */
  .locked .main input { pointer-events: none; }
  .locked .main :global(img.badge) { opacity: .55; }
  .locked .paint { opacity: .7; }
  .why { display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-fine); font-weight: 500; color: var(--dim); }
  .why :global(svg) { flex: none; }
  @media (hover: hover) { .opt:hover { color: var(--text); } }
  .opt:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (forced-colors: active) { .on .dot::after { background: Highlight; } .on .dot { border-color: Highlight; } }
</style>
