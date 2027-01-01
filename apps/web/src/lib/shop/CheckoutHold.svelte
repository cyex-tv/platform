<script lang="ts">
  // The notice over the whole window while a code's checkout runs in another tab (/redeem, ADR 0110):
  // nothing is added until that checkout is finished, how long the code is held, and how to come back
  // to it. The page behind asks whether it was finished and changes `state`; this only shows it.
  // The one modal dialog, made as large as the window: focus stays inside, and Escape is "Finish later".
  // The time left counts in minutes and is never announced; a change of state moves focus to its title.
  import { tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean, dateTime } from '$lib/format';
  import { daysText } from '$lib/subscription/hub';
  import { timeLeft } from './trial';

  type Props = {
    open: boolean;
    /** The code's own name, and the days it gives. */
    name: string;
    days: number;
    heldUntil: string;
    /** The checkout, already checked to be a payment page's address. */
    url: string;
    /** The browser stopped the new tab: the checkout is a normal link in this tab instead, and comes back here. */
    blocked: boolean;
    state: 'waiting' | 'done' | 'ended';
    /** Once done: when the free days end. */
    until: string | null;
    onreopen: () => void;
    onclose: () => void;
  };
  // `view`: a local called `state` would clash with the $state rune.
  let { open, name, days, heldUntil, url, blocked, state: view, until, onreopen, onclose }: Props = $props();

  const id = $props.id();
  let dlg = $state<Dialog>();
  let title = $state<HTMLElement>();
  let now = $state(Date.now());
  const left = $derived(timeLeft(heldUntil, now));

  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.isOpen()) {
      dlg.open();
      void tick().then(() => title?.focus());
    }
    else if (!open && dlg.isOpen()) dlg.close();
  });

  $effect(() => {
    if (!open || view !== 'waiting') return;
    const look = () => (now = Date.now());
    look();
    const timer = setInterval(look, 5000);
    document.addEventListener('visibilitychange', look);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', look);
    };
  });

  // The buttons change with the state (and with a blocked tab), so the focused one may be gone.
  let shown: string | null = null;
  $effect(() => {
    const key = open ? `${view}:${blocked}` : null;
    const changed = key !== null && shown !== null && shown !== key;
    shown = key;
    if (changed) void tick().then(() => title?.focus());
  });
</script>

<!-- Closed from outside (`open` turned false) is not an answer, so only the person's own closing is told. -->
<Dialog bind:this={dlg} bare class="checkout-hold" titleId="{id}-title" describedby="{id}-lead" onclose={() => open && onclose()}>
  <div class="room">
    <div class="col">
      <span class="sign" class:done={view === 'done'}><Icon name={view === 'done' ? 'check' : view === 'ended' ? 'ticket' : 'credit-card'} size={22} /></span>
      {#if view === 'done'}
        <h2 id="{id}-title" aria-describedby="{id}-lead" bind:this={title} tabindex="-1">Your reward is added</h2>
        <p class="lead" id="{id}-lead">Your free trial has started.{until ? ` Free until ${dateTime(until)}.` : ''}</p>
        <div class="acts">
          <a class="btn btn-primary" href="/me/subscription">Open subscription</a>
          <button class="btn" type="button" onclick={() => dlg?.close()}>Close</button>
        </div>
      {:else if view === 'ended'}
        <h2 id="{id}-title" aria-describedby="{id}-lead" bind:this={title} tabindex="-1">The code is no longer held for you</h2>
        <p class="lead" id="{id}-lead">If you didn’t finish the checkout, nothing was added and nothing was charged. In about 10 minutes you can enter the code again, if it still works.</p>
        <p class="note">Just finished? Your free days show on the <a href="/me/subscription">subscription page</a> once it’s confirmed.</p>
        <div class="acts"><button class="btn btn-primary" type="button" onclick={() => dlg?.close()}>Back to the code</button></div>
      {:else}
        <h2 id="{id}-title" aria-describedby="{id}-lead" bind:this={title} tabindex="-1">Finish the checkout to get your reward</h2>
        <p class="lead" id="{id}-lead">{blocked ? 'Your browser blocked the new tab, so open the checkout below.' : 'The checkout is open in another tab.'} Nothing is added to your account until you finish it.</p>
        <dl>
          <dt>Code</dt><dd><bdi>{clean(name)}</bdi></dd>
          <dt>Reward</dt><dd>{days ? `${daysText(days)} of subscription` : 'Free days of subscription'}</dd>
          <dt>Held for you until</dt><dd class="num">{dateTime(heldUntil)}</dd>
          <dt>Time left</dt><dd class="num">{left ?? 'Less than a minute'}</dd>
        </dl>
        <p class="note">No time now? Enter the same code again before then to continue. After that it’s no longer held for you, and it doesn’t count as used.</p>
        <div class="acts">
          {#if blocked}
            <a class="btn btn-primary" href={url} rel="noopener">Open checkout<Icon name="arrow-right" size={16} /></a>
          {:else}
            <button class="btn btn-primary" type="button" onclick={onreopen}>Open checkout again<Icon name="arrow-up-right" size={16} /></button>
          {/if}
          <button class="btn" type="button" onclick={() => dlg?.close()}>Finish later</button>
        </div>
      {/if}
    </div>
  </div>
</Dialog>

<style>
  /* The whole window. The least size a pop-up is given while open (lib/shell/dialogs.ts) would outlast a
     change of the window's height, so it is turned off here. It fades in place, with no scale.
     100%, not 100vw: the page keeps room for its scrollbar, which would cover the right side. */
  :global(dialog.ui-dialog.checkout-hold) { width: 100%; max-width: 100%; height: 100dvh; max-height: 100dvh; min-width: 0 !important; min-height: 0 !important;
    margin: 0; border: 0; border-radius: 0; background: var(--bg); box-shadow: none; overflow-y: auto; overscroll-behavior: contain; scale: 1;
    transition-property: opacity, overlay, display; transition-behavior: normal, allow-discrete, allow-discrete; }
  .room { box-sizing: border-box; display: grid; place-items: center; min-height: 100%;
    padding: calc(32px + env(safe-area-inset-top, 0px)) var(--page-pad) calc(32px + env(safe-area-inset-bottom, 0px)); }
  .col { display: grid; justify-items: start; gap: 16px; width: 100%; max-width: 560px; min-width: 0; }
  .sign { display: grid; place-items: center; width: 48px; height: 48px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface); color: var(--muted); }
  .sign.done { border-color: var(--accent-border); color: var(--accent-text); }
  h2 { margin: 8px 0 0; font-size: var(--t-h3-sub); font-weight: 600; line-height: 1.1; letter-spacing: -.03em; text-wrap: balance; }
  /* Focused by script only, so it's read aloud; nothing to press, so no ring. */
  h2:focus { outline: none; }
  p { margin: 0; text-wrap: pretty; }
  .lead { max-width: none; font-size: var(--t-body); line-height: 1.55; }
  .note { font-size: var(--t-small); line-height: 1.55; color: var(--muted); }
  dl { box-sizing: border-box; display: grid; grid-template-columns: auto minmax(0, 1fr); width: 100%; margin: 4px 0; padding: 4px 16px; border: 1px solid var(--border); border-radius: var(--radius-card);
    background: var(--surface); font-size: var(--t-small); line-height: 1.45; }
  dt, dd { margin: 0; padding: 11px 0; }
  dt { padding-right: 24px; color: var(--muted); }
  dd { min-width: 0; text-align: right; font-weight: 500; overflow-wrap: anywhere; }
  dt:not(:first-of-type), dd:not(:first-of-type) { border-top: 1px solid var(--border); }
  .num { font-variant-numeric: tabular-nums; }
  .acts { display: flex; flex-wrap: wrap; gap: 12px; margin-top: 8px; }
  /* Dialogs draw the ring inside a button, where it has the primary one's own colour. */
  .acts .btn:focus-visible { outline-offset: 2px; }
  @media (max-width: 479.98px) {
    .acts { display: grid; width: 100%; }
    dt { padding-right: 12px; }
  }
</style>
