<script lang="ts">
  // The original and its seasonal version side by side, big, on one chat ground: dark or light,
  // switched in the header (remembered for this tab, with the review queue's own ground).
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { clean } from '$lib/format';
  import { ready } from '$lib/emote';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';

  type Props = { original: EmoteFieldsFragment | null; version: EmoteFieldsFragment | null; season: string };
  let { original, version, season }: Props = $props();

  type Ground = 'dark' | 'light';
  const GROUNDS = [
    { value: 'dark' as Ground, label: 'Dark chat', icon: 'moon' as const },
    { value: 'light' as Ground, label: 'Light chat', icon: 'sun' as const },
  ];
  function readGround(): Ground {
    try { return sessionStorage.getItem('review.ground') === 'light' ? 'light' : 'dark'; } catch { return 'dark'; }
  }
  let ground = $state<Ground>(readGround());
  function setGround(g: Ground) {
    ground = g;
    try { sessionStorage.setItem('review.ground', g); } catch { /* private mode: not remembered */ }
  }
  const groundLabel = $derived(GROUNDS.find((g) => g.value === ground)!.label);
</script>

{#snippet side(e: EmoteFieldsFragment | null, tag: string)}
  <figure>
    <figcaption><span>{tag}</span>{#if e}<a href="/emotes/{encodeURIComponent(e.id)}" target="_blank" rel="noopener"><bdi>{clean(e.name)}</bdi></a>{:else}<b>Deleted emote</b>{/if}</figcaption>
    <div class="pic">
      {#if e && ready(e)}<EmotePicture emote={e} shown={112} eager alt="{tag}: {e.name}" />{:else}<span class="none">{e ? 'Processing…' : 'Gone'}</span>{/if}
    </div>
  </figure>
{/snippet}

<section class="compare" data-theme={ground} aria-label="Original and version on {groundLabel.toLowerCase()}">
  <div class="head"><span class="tag">{groundLabel}</span><Segmented label="Chat ground" size="s" height={28} iconOnly options={GROUNDS} value={ground} onchange={setGround} /></div>
  <div class="pair">
    {@render side(original, 'Original')}
    <Icon name="arrow-right" size={20} />
    {@render side(version, `${season} version`)}
  </div>
</section>

<style>
  .compare { display: grid; border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; background: var(--bg); color: var(--text); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 2px 6px 2px 0; border-bottom: 1px solid var(--border); }
  .tag { padding: 6px 12px; font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .pair { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 10px; padding: 16px; color: var(--dim); }
  figure { display: grid; gap: 8px; margin: 0; min-width: 0; }
  figcaption { display: flex; justify-content: space-between; gap: 8px; min-width: 0; font-size: var(--t-fine); color: var(--muted); }
  figcaption a, figcaption b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); font-weight: 600; text-decoration: none; }
  @media (hover: hover) { figcaption a:hover { text-decoration: underline; text-underline-offset: 2px; } }
  .pic { display: grid; place-items: center; height: 150px; padding: 8px; border: 1px solid var(--border); border-radius: var(--radius); }
  /* The picture keeps its 1x size attributes; show it at 112px tall so the two can be compared. */
  .pic :global(img) { width: auto; height: 112px; max-width: 100%; object-fit: contain; }
  .none { font-size: var(--t-fine); color: var(--dim); }
  @container (max-width: 520px) {
    .pair { grid-template-columns: minmax(0, 1fr); }
    .pair > :global(svg) { justify-self: center; rotate: 90deg; }
    .pic { height: 120px; }
    .pic :global(img) { height: 96px; }
  }
</style>
