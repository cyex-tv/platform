<script lang="ts">
  // A small info icon beside a title that holds its explanation: shown on mouse hover (after the usual delay),
  // on keyboard focus, and on a tap. The text is drawn in the top layer beside the icon (under it where there is
  // no room), so a scrolling form or a dialog never cuts it off and nothing moves.
  //   <label for="x">Private</label><InfoTip label="Private" text="Only for your own channel." id="x-tip" />
  // `id` names the text, so the field can point at it with aria-describedby.
  import { onDestroy } from 'svelte';
  import Icon from './Icon.svelte';
  import { tipPlace } from './info-tip';

  type Props = { label: string; text: string; id?: string };
  const uid = $props.id();
  let { label, text, id = `tip-${uid}` }: Props = $props();

  let host = $state<HTMLElement>();
  let tip = $state<HTMLElement>();
  let open = $state(false);
  let at = $state({ left: 0, top: 0 });
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  function show() {
    clearTimeout(timer);
    if (open || !tip || !host) return;
    tip.showPopover?.();
    open = true;
    at = tipPlace(host.getBoundingClientRect(), { width: tip.offsetWidth, height: tip.offsetHeight }, { width: innerWidth, height: innerHeight });
  }
  function hide() {
    clearTimeout(timer);
    if (!open) return;
    tip?.hidePopover?.();
    open = false;
  }
  const later = (run: () => void, ms: number) => {
    clearTimeout(timer);
    timer = setTimeout(run, ms);
  };
  // A tap shows or hides it; a mouse press leaves the hover alone. The state from before the press counts:
  // the press itself focuses the button.
  let was = false;
</script>

<svelte:window
  onkeydowncapture={(e) => {
    if (!open || e.key !== 'Escape') return;
    e.preventDefault(); // the first Escape puts the text away, not the dialog around it
    e.stopPropagation();
    hide();
  }}
  onscrollcapture={hide}
  onresize={hide}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="it" bind:this={host} onpointerenter={(e) => e.pointerType !== 'touch' && later(show, 200)} onpointerleave={(e) => e.pointerType !== 'touch' && later(hide, 120)}>
  <button
    type="button"
    aria-label="About {label}"
    aria-describedby={id}
    onpointerdown={() => (was = open)}
    onclick={() => (was ? hide() : show())}
    onfocus={(e) => e.currentTarget.matches(':focus-visible') && show()}
    onblur={hide}><Icon name="info" size={14} /></button>
  <span class="tip" class:open popover="manual" role="tooltip" {id} bind:this={tip} style:left="{at.left}px" style:top="{at.top}px">{text}</span>
</span>

<style>
  .it { flex: none; display: inline-flex; }
  button { position: relative; display: inline-grid; place-items: center; width: 24px; height: 24px; padding: 0; border: 0; border-radius: var(--radius-btn);
    background: transparent; color: var(--muted); cursor: help; transition: color var(--fast); }
  button:focus-visible { color: var(--text); }
  @media (hover: hover) { button:hover { color: var(--text); } }
  :global(html[data-input='touch']) button::after { content: ''; position: absolute; inset: -10px; } /* 44px to hit */
  .tip { position: fixed; inset: auto; margin: 0; width: max-content; max-width: min(240px, calc(100vw - 16px)); padding: 7px 9px; border-radius: var(--radius-btn);
    background: var(--elevated, var(--surface)); color: var(--text); border: 1px solid var(--border-strong); box-shadow: var(--shadow-pop);
    font-size: var(--t-fine); font-weight: 400; line-height: 1.45; text-align: left; letter-spacing: normal; text-transform: none; white-space: normal; }
  .tip.open { animation: tip-in var(--dur-pop) ease-out; }
  @keyframes tip-in { from { opacity: 0; } }
</style>
