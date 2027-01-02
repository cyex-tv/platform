<script lang="ts">
  // The bell in the header, on every width (like the deck's Twitch bell): a 40px button with the
  // unread count, opening a panel anchored under it at menu density: a 36px title row with Mark
  // all read, the newest notifications (NotificationList: 40px rows, grouped by day) and a 32px
  // link to the full list (your profile's Notifications tab). On phones the panel is a bottom
  // sheet (its title bar carries Mark all read) and the button is borderless like the other phone
  // header buttons. Enter or Space opens it, Escape closes it with focus back on the bell.
  //
  // Nothing jumps: the list is asked for as soon as the pointer or focus reaches the bell, so it
  // is usually there when the panel opens; if it isn't, skeleton rows hold the panel's height.
  // The header mounts two bells (desktop and phone); only the one on screen renders the list.
  // The count is kept fresh by watchInbox (the AppHeader starts it); new ones also pop up as
  // NotificationToasts.
  import { tick } from 'svelte';
  import { dur } from '$lib/motion';
  import { media, PHONE } from '$lib/media.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { badge } from './notifications';
  import { inbox, loadInbox, markRead, prefetchInbox, type Note } from './inbox.svelte';
  import NotificationList from './NotificationList.svelte';
  import { fromNote, staffMessages } from '$lib/shell/staff-messages.svelte';
  import { notificationsHref } from '$lib/profile/rows';
  import { session } from '$lib/tool/session.svelte';

  /** How many the panel lists; the rest are on the profile tab. */
  const SHOWN = 12;
  /** The panel's tallest (about eight rows), and what is left of it for the list: minus the borders (2), the title row (36), the footer (32) and the body's padding (8). */
  const TALLEST = 440;
  const LIST = TALLEST - 78;

  let { phone = false }: { phone?: boolean } = $props();
  let open = $state(false);
  // Once opened, the list stays mounted (a sheet slides out with its content still in it).
  let opened = $state(false);
  const live = $derived(media(PHONE).matches === phone);
  const shown = $derived(badge(inbox.count));
  const recent = $derived(inbox.items ? inbox.items.slice(0, SHOWN) : null);

  $effect(() => {
    if (!open) return;
    opened = true;
    prefetchInbox();
  });

  // A little bump on the badge when the count goes up. Not on the first count after a page load
  // (the baseline) and not when it goes down.
  let badgeEl = $state<HTMLElement>();
  let last: number | null = null;
  $effect(() => {
    const c = inbox.count;
    const known = inbox.known;
    if (!known) return;
    const was = last;
    last = c;
    const ms = dur(300);
    if (was === null || c <= was || !ms) return;
    // After the badge is in the DOM (a first unread shows it for the first time).
    void tick().then(() => badgeEl?.animate([{ scale: 1 }, { scale: 1.3, offset: 0.4 }, { scale: 1 }], { duration: ms, easing: 'cubic-bezier(.22, 1, .36, 1)' }));
  });

  function pick(n: Note) {
    if (!n.read) void markRead([n.id]);
    open = false;
    // A staff message has no page: it opens in full.
    const m = fromNote(n);
    if (m) staffMessages.reading = m;
  }
  function markAll() {
    if (inbox.count && !inbox.marking) void markRead();
  }
</script>

{#snippet all()}
  <!-- Always there (it only dims with nothing unread), so the title row never changes and focus is never dropped. -->
  <button class="markall" type="button" aria-disabled={!inbox.count || inbox.marking} onclick={markAll}>Mark all read</button>
{/snippet}

<Popover label="Notifications" align="end" width="352px" tallest={TALLEST} sheet stable dense bind:open sheetActions={all}>
  {#snippet trigger(props)}
    <button
      class="bell"
      class:phone
      type="button"
      {...props}
      aria-label={inbox.count ? `Notifications, ${shown === '99+' ? 'more than 99' : shown} unread` : 'Notifications'}
      onpointerenter={prefetchInbox}
      onpointerdown={prefetchInbox}
      onfocus={prefetchInbox}
    >
      <Icon name="bell" size={18} />
      {#if shown}<span class="badge" aria-hidden="true" bind:this={badgeEl}>{shown}</span>{/if}
    </button>
  {/snippet}
  {#snippet head()}
    <h2 class="title">Notifications</h2>
    {@render all()}
  {/snippet}
  {#if live && (open || opened)}
    {#if recent === null && inbox.error}
      <p class="none" role="alert"><span>Couldn’t load notifications</span><button class="retry" type="button" onclick={() => loadInbox()}>Try again</button></p>
    {:else if recent && recent.length === 0}
      <p class="none"><Icon name="bell" size={16} />All quiet here.</p>
    {:else}
      <NotificationList items={recent} hold={LIST} onpick={pick} onread={(x) => markRead([x.id])} />
    {/if}
  {/if}
  {#snippet footer()}
    <a class="all" href={notificationsHref(session.me?.id)} onclick={() => (open = false)}>View all notifications<Icon name="chevron-right" size={14} /></a>
  {/snippet}
</Popover>

<style>
  .bell { position: relative; width: var(--ctl-h); height: var(--ctl-h); flex: none; display: inline-grid; place-items: center; padding: 0;
    border: 1px solid var(--border); border-radius: var(--radius-btn); background: transparent; color: var(--muted); cursor: pointer;
    transition: color var(--fast), border-color var(--fast), background-color var(--fast), transform var(--dur-press) ease-out; }
  .bell:active { transform: scale(var(--press)); }
  .bell[aria-expanded='true'] { color: var(--text); background: var(--surface-hover); border-color: var(--border-strong); }
  .badge { position: absolute; top: -6px; right: -6px; min-width: 18px; height: 18px; padding: 0 5px; border-radius: var(--radius-pill);
    background: var(--primary); color: var(--primary-ink); font-size: 11px; font-weight: 600; line-height: 18px; text-align: center;
    font-variant-numeric: tabular-nums; box-shadow: 0 0 0 2px var(--bg); }
  .title { margin: 0; font-size: var(--t-nav); font-weight: 600; line-height: 20px; }
  /* Mark all read: a 32px (--ctl-s) text button, in the panel's title row and in the sheet's title bar. */
  .markall { height: var(--ctl-s); padding: 0 8px; border: 0; border-radius: var(--radius); background: none; color: var(--muted); font: inherit;
    font-size: var(--t-fine); font-weight: 500; line-height: 1; white-space: nowrap; cursor: pointer; transition: color var(--fast), background-color var(--fast); }
  .markall[aria-disabled='true'] { color: var(--dim); opacity: .55; cursor: default; }
  .markall:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .markall:active:not([aria-disabled='true']) { opacity: .6; transition: none; }
  /* Nothing there, or it couldn't load: one line, 96px. */
  .none { display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 96px; margin: 0; padding: 0 12px; color: var(--dim);
    font-size: var(--t-nav); line-height: 20px; text-align: center; }
  .retry { height: var(--ctl-s); padding: 0 8px; border: 0; border-radius: var(--radius); background: none; color: var(--accent-text); font: inherit; font-weight: 500;
    cursor: pointer; }
  .retry:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .phone { border-color: transparent; }
  .phone .badge { top: 0; right: 0; }
  .all { display: flex; align-items: center; justify-content: space-between; width: 100%; min-height: var(--ctl-s); padding: 0 var(--menu-row-pad);
    border-radius: var(--radius); color: var(--accent-text); font-size: var(--t-nav); font-weight: 500; text-decoration: none;
    transition: background-color var(--fast); }
  .all:focus-visible { outline-offset: -2px; }
  @media (hover: hover) {
    .bell:hover { color: var(--text); border-color: var(--border-strong); background: var(--surface-hover); }
    .markall:not([aria-disabled='true']):hover { color: var(--text); background: var(--row-hover); }
    .all:hover { background: var(--row-hover); }
  }
  @media (forced-colors: active) { .badge { border: 1px solid CanvasText; } .bell[aria-expanded='true'] { outline: 2px solid Highlight; } }
  :global(html[data-input='touch']) .bell::after { content: ''; position: absolute; inset: -2px; }
  :global(html[data-input='touch']) .phone { width: 44px; height: 44px; }
  :global(html[data-input='touch']) .markall, :global(html[data-input='touch']) .retry { height: 44px; padding: 0 10px; font-size: var(--t-small); }
  :global(html[data-input='touch']) .all { min-height: 44px; }
</style>
