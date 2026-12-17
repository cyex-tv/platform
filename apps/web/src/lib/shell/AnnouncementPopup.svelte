<script lang="ts">
  // The site's pop-up announcements, set by staff on /admin/announcements. One window at a time,
  // newest first, shown when a page opens: a title, the text, the announcement's emote or badge
  // when it has one, and an optional button to its link. Closing it (x, Escape, a click outside
  // or "Got it") puts it away on this device (a cookie by ID and text version, so signed out too
  // and an edited text shows again); the next pop-up then follows. Never over another dialog: it
  // waits until the free-trial offer or whatever else is open has closed, the same way the
  // campaign pop-up does.
  import { onMount, tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import { loadCatalog, type Badge } from '$lib/cosmetics/store.svelte';
  import { ready } from '$lib/emote';
  import { announcementKey, external, safeLink } from './announcement';
  import { popups, type Announcement } from './announcement.svelte';

  let dlg = $state<Dialog>();
  /** On screen: kept while it shows, so a fresh read doesn't swap it under the reader. */
  let shown = $state<Announcement | null>(null);
  let badge = $state<Badge | null>(null);
  let gotIt = $state<HTMLButtonElement>();
  const candidate = $derived(popups.next);
  const href = $derived(safeLink(shown?.linkUrl));

  onMount(() => popups.load());

  const anyOpen = () => !!document.querySelector('dialog[open]');

  // Opens when there is one to show; while another dialog is open it waits for it to close.
  $effect(() => {
    if (!candidate || shown) return;
    const a = candidate;
    let stale = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const tryOpen = () => {
      if (stale || shown || anyOpen()) return;
      shown = a;
      // Focus lands on "Got it" (not on the x, which would show its tooltip at once).
      void tick().then(() => {
        dlg?.open();
        gotIt?.focus();
      });
    };
    const watch = new MutationObserver(() => {
      clearTimeout(settle);
      if (!anyOpen()) settle = setTimeout(tryOpen, 450);
    });
    watch.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });
    // A moment after the page is up, so the first-visit dialogs that open on load get there first.
    settle = setTimeout(tryOpen, 900);
    return () => {
      stale = true;
      clearTimeout(settle);
      watch.disconnect();
    };
  });

  $effect(() => {
    const id = shown?.badgeId;
    badge = null;
    if (!id) return;
    loadCatalog()
      .then((c) => {
        if (shown?.badgeId === id) badge = c.badges.get(id) ?? null;
      })
      .catch(() => {});
  });

  // Any way of closing puts this one away; the next pop-up then gets its turn.
  function closed() {
    if (shown) popups.close(announcementKey(shown));
    shown = null;
  }
</script>

<Dialog bind:this={dlg} bare class="popup-dlg" titleId="popup-title" describedby="popup-text" onclose={closed}>
  {#if shown}
    <div class="head">
      {#if shown.emote && ready(shown.emote)}
        <span class="art"><EmotePicture emote={shown.emote} alt="" class="pic" eager /></span>
      {:else if badge}
        <span class="art"><BadgeIcon {badge} size={28} /></span>
      {/if}
      <h2 class="ui-dialog-title" id="popup-title"><bdi>{shown.title ?? shown.text}</bdi></h2>
      <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={() => dlg?.close()} />
    </div>
    <p class="text" id="popup-text"><bdi>{shown.details || shown.text}</bdi></p>
    <footer>
      {#if href}
        <a class="ui-btn secondary" {href} target={external(href) ? '_blank' : undefined} rel={external(href) ? 'noopener noreferrer' : undefined} onclick={() => dlg?.close()}>{shown.linkLabel || 'Learn more'}</a>
      {/if}
      <button class="ui-btn primary" type="button" bind:this={gotIt} onclick={() => dlg?.close()}>Got it</button>
    </footer>
  {/if}
</Dialog>

<style>
  :global(.ui-dialog.popup-dlg) { width: min(460px, calc(100vw - 24px)); }
  .head { display: flex; align-items: center; gap: 12px; padding: 16px 12px 0 16px; }
  .head h2 { flex: 1; min-width: 0; }
  .art { flex: none; display: inline-flex; align-items: center; }
  .art :global(.pic) { height: 32px; width: auto; max-width: 96px; object-fit: contain; }
  .text { margin: 0; padding: 12px 16px 16px; font-size: var(--t-ui); line-height: 1.5; color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
</style>
