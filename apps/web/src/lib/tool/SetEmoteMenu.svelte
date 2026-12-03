<script lang="ts">
  // The menu of one emote in the set editor (the context-menu key, Shift+F10 or the ⋯ on the
  // focused tile): Rename and Remove. Under the tile's corner, 8px inside the window, in the top
  // layer; ↑ ↓ Home End move, Escape, Tab, a click outside, scrolling or resizing close it and
  // focus goes back to the tile. The cyex menu pattern of sets/SetMenu.
  import { tick } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { pop } from '$lib/motion';

  type Props = {
    name: string;
    x: number;
    y: number;
    onrename: () => void;
    onremove: () => void;
    onclose: (refocus: boolean) => void;
  };
  let { name, x, y, onrename, onremove, onclose }: Props = $props();

  let el = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);

  $effect(() => {
    void x;
    void y;
    void place();
  });

  async function place() {
    await tick();
    if (!el) return;
    try {
      el.showPopover();
    } catch {
      /* no top layer: fixed position still works */
    }
    const g = 8;
    left = Math.round(Math.min(Math.max(x, g), innerWidth - g - el.offsetWidth));
    top = Math.round(y + el.offsetHeight + g > innerHeight ? Math.max(g, y - el.offsetHeight) : y);
    items()[0]?.focus({ preventScroll: true });
  }

  // The page moved under it: the menu goes, and focus returns to the tile when it was in the menu.
  const away = () => onclose(!!el?.contains(document.activeElement));
  const items = () => [...(el?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];

  function onkeydown(e: KeyboardEvent) {
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLElement);
    let next = -1;
    if (e.key === 'ArrowDown') next = (at + 1) % list.length;
    else if (e.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = list.length - 1;
    else if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
      return;
    }
    if (next >= 0) {
      e.preventDefault();
      list[next]?.focus();
    }
  }
</script>

<svelte:window onscroll={away} onresize={away} onblur={away} />
<svelte:document
  onpointerdown={(e) => {
    if (el && !el.contains(e.target as Node)) onclose(false);
  }}
/>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" aria-label="Emote {name}" popover="manual" bind:this={el} style:left="{left}px" style:top="{top}px"
  {onkeydown} oncontextmenu={(e) => e.preventDefault()} in:pop={{ duration: 120 }} data-testid="set-emote-menu">
  <button role="menuitem" class="item" type="button" tabindex="-1" onclick={onrename}><Icon name="pencil" size={14} /><span>Rename</span></button>
  <hr />
  <button role="menuitem" class="item danger" type="button" tabindex="-1" onclick={onremove}><Icon name="trash" size={14} /><span>Remove</span></button>
</div>

<style>
  .menu { position: fixed; inset: auto; margin: 0; z-index: var(--z-pop); min-width: 160px; max-width: min(300px, calc(100vw - 16px)); padding: 3px;
    border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--elevated); box-shadow: var(--shadow-pop);
    color: var(--text); overflow: visible; transform-origin: 0 0; }
  .item { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 28px; padding: 0 8px; border: 0; border-radius: var(--radius);
    background: none; color: var(--text); font: inherit; font-size: var(--t-fine); line-height: 1.2; text-align: left; cursor: pointer; }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .item:focus:not(:focus-visible) { outline: none; }
  .danger, .danger :global(svg) { color: var(--red); }
  hr { margin: 3px -3px; border: 0; border-top: 1px solid var(--border); }
  @media (hover: hover) { .item:hover { background: var(--surface-hover); } }
  @media (hover: none) and (pointer: coarse) { .item { min-height: 44px; font-size: var(--t-nav); } }
</style>
