<script lang="ts" module>
  // When the last tooltip hid, so moving along a row of icon buttons shows the next tooltip at
  // once instead of waiting out the delay again (Emil: warm tooltips).
  let lastHide = 0;
  const WARM_MS = 500;
  /** The gap a tooltip keeps from the window's edge. */
  const EDGE = 4;
  /** How far (px) a tooltip centred on a button must move sideways to stay inside the window (or the pop-up, which cuts it off; `buttonLeft` counts from its edge). */
  export function tipShift(buttonLeft: number, buttonWidth: number, tipWidth: number, windowWidth: number): number {
    const left = buttonLeft + buttonWidth / 2 - tipWidth / 2;
    const right = left + tipWidth;
    if (tipWidth + 2 * EDGE >= windowWidth) return 0;
    if (left < EDGE) return EDGE - left;
    if (right > windowWidth - EDGE) return windowWidth - EDGE - right;
    return 0;
  }
</script>

<script lang="ts">
  // An icon-only control: `label` is its accessible name and its tooltip (shown on mouse hover
  // after a short delay, at once within half a second of another one hiding, and at once on
  // keyboard focus). A link when `href` is set. Touch screens get a 44px target.
  import { onDestroy, tick } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from './Icon.svelte';

  type Props = Omit<HTMLButtonAttributes, 'children'> & {
    label: string;
    icon: IconName;
    href?: string;
    size?: 's' | 'm';
    variant?: 'ghost' | 'outline';
    /** Where the tooltip shows; `bottom-end` lines it up with the button's right edge (a button at the window's edge). */
    tip?: 'bottom' | 'bottom-end' | 'top' | 'none';
    pressed?: boolean;
  };
  let { label, icon, href, size = 'm', variant = 'ghost', tip = 'bottom', pressed, class: cls = '', ...rest }: Props = $props();

  let warm = $state(false);
  let shift = $state(0);
  let tipEl: HTMLElement | undefined = $state();
  let host: HTMLElement | undefined = $state();
  // The tooltip exists only while it shows (`on`), so a hidden one never takes room: at the window's edge it
  // used to widen the page. It is built on hover or focus, measured then (once, no window listener) and faded
  // in a frame later (`vis`). The mouse waits out --delay-tip; focus and a warm tooltip show at once.
  let on = $state(false);
  let vis = $state(false);
  let slow = $state(false);
  let off: ReturnType<typeof setTimeout> | undefined;
  let frame = 0;
  /** Keeps a centred tooltip inside the window. */
  const fit = () => {
    if (!tipEl || !host || tip === 'bottom-end') return;
    const b = host.getBoundingClientRect();
    const pop = host.closest('dialog')?.getBoundingClientRect();
    const left = Math.max(0, pop?.left ?? 0);
    const right = Math.min(document.documentElement.clientWidth, pop?.right ?? Infinity);
    shift = tipShift(b.left - left, b.width, tipEl.offsetWidth, right - left);
  };
  async function show(mouse: boolean) {
    clearTimeout(off);
    cancelAnimationFrame(frame);
    slow = mouse && !warm;
    on = true;
    await tick();
    fit();
    frame = requestAnimationFrame(() => (vis = on));
  }
  function hide() {
    cancelAnimationFrame(frame);
    vis = false;
    clearTimeout(off);
    off = setTimeout(() => (on = false), 160);
  }
  onDestroy(() => {
    clearTimeout(off);
    if (frame) cancelAnimationFrame(frame);
  });
  const enter = (e: PointerEvent) => {
    if (tip === 'none' || e.pointerType === 'touch') return;
    warm = performance.now() - lastHide < WARM_MS;
    void show(true);
  };
  const leave = () => {
    lastHide = performance.now();
    warm = false;
    hide();
  };
  const focus = (e: FocusEvent) => {
    if (tip !== 'none' && (e.currentTarget as HTMLElement).matches(':focus-visible')) void show(false);
  };
</script>

{#if href}
  <a class="ib {size} {variant} {cls}" class:warm {href} aria-label={label} bind:this={host} style:--tip-x="{shift}px" onpointerenter={enter} onfocus={focus} onblur={hide} onpointerleave={leave}>
    <Icon name={icon} size={size === 's' ? 16 : 18} />
    {#if on}<span class="tip {tip}" class:vis class:slow aria-hidden="true" bind:this={tipEl}>{label}</span>{/if}
  </a>
{:else}
  <button
    class="ib {size} {variant} {cls}"
    class:warm
    bind:this={host}
    style:--tip-x="{shift}px"
    type="button"
    aria-label={label}
    aria-pressed={pressed}
    {...rest}
    onfocus={(e) => {
      focus(e);
      rest.onfocus?.(e);
    }}
    onblur={(e) => {
      hide();
      rest.onblur?.(e);
    }}
    onpointerenter={(e) => {
      enter(e);
      rest.onpointerenter?.(e);
    }}
    onpointerleave={(e) => {
      leave();
      rest.onpointerleave?.(e);
    }}
  >
    <Icon name={icon} size={size === 's' ? 16 : 18} />
    {#if on}<span class="tip {tip}" class:vis class:slow aria-hidden="true" bind:this={tipEl}>{label}</span>{/if}
  </button>
{/if}

<style>
  .ib { position: relative; flex: none; display: inline-grid; place-items: center; padding: 0;
    border-radius: var(--radius-btn); border: 1px solid transparent; background: transparent; color: var(--muted);
    cursor: pointer; font: inherit;
    transition: color var(--fast), border-color var(--fast), background-color var(--fast),
      transform var(--dur-press) ease-out; }
  .m { width: var(--ctl-h); height: var(--ctl-h); }
  .s { width: 32px; height: 32px; }
  .s::after { content: ''; position: absolute; inset: -4px; } /* 40px to hit, 32px to see */
  /* Touch: 44px whatever the size (mobile-native). */
  :global(html[data-input='touch']) .m, :global(html[data-input='touch']) .s { width: 44px; height: 44px; }
  :global(html[data-input='touch']) .s::after { inset: 0; }
  .outline { border-color: var(--border); }
  .ib[aria-pressed='true'] { color: var(--accent-text); } /* pressed = the accent icon: no fill, border change or bar */
  .ib:active { transform: scale(var(--press)); }
  .ib:focus-visible { color: var(--text); }
  /* High contrast drops the accent icon: a pressed button keeps a system-colour outline. */
  @media (forced-colors: active) { .ib[aria-pressed='true']:not(:focus-visible) { outline: 1px solid Highlight; outline-offset: -2px; } }

  .tip { position: absolute; left: 50%; z-index: var(--z-tip); padding: 5px 8px; border-radius: var(--radius-btn);
    background: var(--text); color: var(--bg); font-size: var(--t-fine); font-weight: 500; line-height: 1.2; white-space: nowrap;
    max-width: min(320px, calc(100vw - 16px)); overflow: hidden; text-overflow: ellipsis;
    pointer-events: none; opacity: 0; transform: translateX(calc(-50% + var(--tip-x, 0px))) scale(.97);
    transition: opacity var(--dur-pop) ease-out, transform var(--dur-pop) ease-out; }
  .tip.bottom { top: calc(100% + 6px); transform-origin: 50% 0; }
  .tip.top { bottom: calc(100% + 6px); transform-origin: 50% 100%; }
  /* At the right edge of a row: lined up with the button's right edge, so it never runs past the window. */
  .tip.bottom-end { top: calc(100% + 6px); left: auto; right: 0; transform: scale(.97); transform-origin: 100% 0; }
  .tip.vis { opacity: 1; transform: translateX(calc(-50% + var(--tip-x, 0px))); }
  .tip.vis.bottom-end { transform: none; }
  /* The mouse waits out the delay; a warm tooltip (another just hid) and focus show at once and without the scale. */
  @media (hover: hover) { .tip.vis.slow { transition-delay: var(--delay-tip); } }
  .ib.warm .tip { transition-duration: 0s; }
  @media (prefers-reduced-motion: reduce) {
    :global(html:not([data-motion='full'])) .tip { transform: translateX(calc(-50% + var(--tip-x, 0px))); }
    :global(html:not([data-motion='full'])) .tip.bottom-end { transform: none; }
  }
  @media (hover: hover) {
    .ib:hover { color: var(--text); }
    .ib[aria-pressed='true']:hover { color: var(--accent-text); }
    .outline:hover { border-color: var(--border-strong); }
  }
</style>
