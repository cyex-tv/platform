<script lang="ts">
  // The Cosmetics tab as everyone sees it: the paint and badge the account shows next to its name
  // in Twitch and Kick chat. Only what is already public (it is drawn on the name everywhere):
  // never what else the account owns, since when, or how it came. The owner and editors with
  // PROFILE get the picker (CosmeticsPicker) in this tab instead. Each one opens its preview
  // (CosmeticPreview, ADR 0052): a click anywhere on it, with a visible Preview cue.
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import CosmeticPreview from '$lib/cosmetics/CosmeticPreview.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, NO_LOOK, seedLook, wantLooks, type Look } from '$lib/cosmetics/store.svelte';
  import { clean, iso } from '$lib/format';
  import PageHead from '$lib/tool/PageHead.svelte';

  type Props = { accountId: string; name: string; seed?: Look | null};
  let { accountId, name, seed = null }: Props = $props();

  $effect(() => {
    if (seed) seedLook(accountId, seed);
    else wantLooks([accountId]);
  });
  const look = $derived(looks[accountId] ?? seed ?? NO_LOOK);
  const who = $derived(iso(clean(name)));
</script>

<PageHead title="Cosmetics" line={`The badge and paint ${who} shows in Twitch and Kick chat for everyone using cyex.tv.`} />

<div class="shown">
  <section class="panel" aria-labelledby="sc-paint">
    <h2 id="sc-paint">Paint</h2>
    {#if look.paint}
      {@const pt = look.paint}
      <CosmeticPreview kind="paint" paint={pt} name={clean(name)} how="public" align="end">
        {#snippet trigger(p)}
          <button class="tile" type="button" {...p} aria-label="Preview paint: {clean(pt.name)}">
            <span class="value paint"><PaintedName name={clean(name)} paint={pt} color={look.nameColor} /></span>
            <span class="sub"><bdi>{clean(pt.name)}</bdi></span>
            <span class="peek"><Icon name="eye" size={14} />Preview</span>
          </button>
        {/snippet}
      </CosmeticPreview>
    {:else}
      <p class="value none">No paint</p>
    {/if}
  </section>
  <section class="panel" aria-labelledby="sc-badge">
    <h2 id="sc-badge">Badge</h2>
    {#if look.badge}
      {@const b = look.badge}
      <CosmeticPreview kind="badge" badge={b} name={clean(name)} how="public" align="end">
        {#snippet trigger(p)}
          <button class="tile" type="button" {...p} aria-label="Preview badge: {clean(b.name)}">
            <span class="value"><BadgeIcon badge={b} size={32} /><bdi>{clean(b.name)}</bdi></span>
            <span class="peek"><Icon name="eye" size={14} />Preview</span>
          </button>
        {/snippet}
      </CosmeticPreview>
    {:else}
      <p class="value none">No badge</p>
    {/if}
  </section>
</div>

<style>
  .shown { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(280px, 100%), 1fr)); gap: 12px; }
  .panel { display: grid; align-content: start; gap: 8px; min-height: 112px; padding: 14px 16px 16px; background: var(--surface);
    border: 1px solid var(--border); border-radius: var(--radius-card); }
  /* The pop-root the preview wraps its trigger in fills the panel's width. */
  .panel > :global(.pop-root) { display: flex; min-width: 0; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; }
  .tile { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; column-gap: 10px; width: 100%; min-width: 0; min-height: 44px; margin: 0 -8px; padding: 4px 8px;
    border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; transition: background-color var(--fast); }
  .tile:active { opacity: .6; transition: none; }
  .tile:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 0; }
  @media (hover: hover) { .tile:hover { background: var(--surface-hover); } .tile:hover .peek { color: var(--text); } }
  .peek { display: inline-flex; align-items: center; gap: 4px; grid-row: 1; grid-column: 2; font-size: var(--t-fine); font-weight: 500; color: var(--dim); white-space: nowrap; }
  .peek :global(svg) { flex: none; }
  .value { display: flex; align-items: center; gap: 10px; min-height: 36px; margin: 0; min-width: 0; font-size: var(--t-ui); font-weight: 600; }
  .value > bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .value.paint { font-size: 20px; overflow-wrap: anywhere; }
  .none { color: var(--muted); font-weight: 500; }
  .sub { grid-column: 1; margin: 0; font-size: var(--t-fine); color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
