<script lang="ts">
  // Your own picture on your profile, with a camera button on its corner (owner only, ADR 0051).
  // A subscriber who may upload gets the file picker at once; the picture shows the upload's
  // progress, then "Processing" while its files are made, then the new picture. Errors are
  // toasts. Anyone who can't upload right now (not a subscriber, stopped by staff) is taken to
  // the Profile picture tab, which says why. No editor: the server crops to the centred square.
  import { goto } from '$app/navigation';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { sectionHref } from './rows';
  import { ACCEPT, avatars, loadMine, upload } from './avatars.svelte';

  type Props = { accountId: string; src: string | null; name: string; size?: number };
  let { accountId, src, name, size = 64 }: Props = $props();

  let input = $state<HTMLInputElement>();
  $effect(() => {
    if (!avatars.mine && !avatars.loading) loadMine().catch(() => {});
  });
  const mine = $derived(avatars.mine);
  // Unknown yet: try the picker; the server says no if it must.
  const may = $derived(!mine || (mine.subscribed && !mine.blocked));
  const up = $derived(avatars.upload);
  const pct = $derived(up ? Math.round(up.share * 100) : 0);
  const label = $derived(
    up ? (up.processing ? 'Processing your new picture' : `Uploading your picture, ${pct}%`) : may ? 'Change profile picture' : 'Profile picture settings',
  );

  function open() {
    if (up) return;
    if (!may) {
      void goto(sectionHref(accountId, 'avatar'));
      return;
    }
    input?.click();
  }

  async function picked(ev: Event) {
    const el = ev.currentTarget as HTMLInputElement;
    const file = el.files?.[0];
    el.value = '';
    if (file) await upload(file);
  }
</script>

<span class="qa" style:width="{size}px" style:height="{size}px">
  <Avatar {src} {name} {size} eager />
  {#if up}
    <span class="busy" aria-hidden="true">
      {#if up.processing}<span class="spin"></span>{:else}<span class="pct ui-num">{pct}%</span><span class="bar" style:transform="scaleX({up.share})"></span>{/if}
    </span>
  {/if}
  <button class="cam" type="button" aria-label={label} title={label} disabled={!!up} onclick={open}>
    <Icon name="camera" size={14} />
  </button>
  <input bind:this={input} class="sr-only" type="file" accept={ACCEPT} tabindex="-1" aria-hidden="true" onchange={picked} />
  <span class="sr-only" aria-live="polite">{up ? label : ''}</span>
</span>

<style>
  .qa { position: relative; display: inline-grid; flex: none; }
  .busy { position: absolute; inset: 0; display: grid; place-items: center; border-radius: var(--radius); overflow: hidden;
    background: color-mix(in srgb, var(--bg) 62%, transparent); color: var(--text); }
  .pct { font-size: 12px; font-weight: 600; }
  .bar { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; background: var(--accent); transform-origin: left; transition: transform var(--fast) linear; }
  .spin { width: 16px; height: 16px; border: 2px solid var(--border-strong); border-top-color: var(--text); border-radius: 50%; animation: ui-spin .8s linear infinite; }
  /* The camera sits on the corner, ringed in the band's ground so it reads as part of the picture. */
  .cam { position: absolute; right: -6px; bottom: -6px; display: grid; place-items: center; width: 26px; height: 26px; padding: 0;
    border: 2px solid var(--cam-ring, var(--surface)); border-radius: var(--radius); background: var(--elevated, var(--surface-2)); color: var(--text);
    cursor: pointer; transition: background var(--fast), color var(--fast); }
  /* A bigger target on touch, the drawn button unchanged. */
  .cam::before { content: ''; position: absolute; inset: -9px; }
  .cam:focus-visible { outline: 2px solid var(--focus, var(--accent)); outline-offset: 1px; }
  .cam:disabled { cursor: progress; color: var(--muted); }
  @media (hover: hover) { .cam:not(:disabled):hover { background: var(--text); color: var(--bg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } .bar { transition: none; } }
</style>
