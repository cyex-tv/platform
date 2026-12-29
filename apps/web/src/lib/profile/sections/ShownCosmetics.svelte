<script lang="ts">
  // The Cosmetics tab as everyone sees it: the paint and badge the account shows next to its name
  // in Twitch and Kick chat, then every badge and paint it owns (owner rule 2026/12/07; never
  // since when or how it came). The owner, editors with PROFILE and staff with cosmetics.grant
  // get the picker (CosmeticsPicker) in this tab instead. Each one opens its preview
  // (CosmeticPreview, ADR 0052): a click anywhere on it.
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import CosmeticPreview from '$lib/cosmetics/CosmeticPreview.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, NO_LOOK, seedLook, wantLooks, type Look } from '$lib/cosmetics/store.svelte';
  import { clean, count, iso } from '$lib/format';
  import { gql } from '$lib/api';
  import { COSMETIC_COLLECTION } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';

  type Props = { accountId: string; name: string; seed?: Look | null};
  let { accountId, name, seed = null }: Props = $props();

  $effect(() => {
    if (seed) seedLook(accountId, seed);
    else wantLooks([accountId]);
  });
  const look = $derived(looks[accountId] ?? seed ?? NO_LOOK);
  const who = $derived(iso(clean(name)));
  const owned = loader(() => gql(COSMETIC_COLLECTION, { accountId }).then((r) => r.cosmeticCollection));
</script>

<PageHead title="Cosmetics" line={`The badge and paint ${who} shows in Twitch and Kick chat for everyone using cyex.tv.`} />

<div class="shown">
  <section class="panel" aria-labelledby="sc-paint">
    <h2 id="sc-paint">Paint</h2>
    {#if look.paint}
      {@const pt = look.paint}
      <CosmeticPreview kind="paint" paint={pt} name={clean(name)} align="end">
        {#snippet trigger(p)}
          <button class="tile" type="button" {...p} aria-label="Preview paint: {clean(pt.name)}">
            <span class="value paint"><PaintedName name={clean(name)} paint={pt} font={look.fontId} color={look.nameColor} /></span>
            <span class="sub"><bdi>{clean(pt.name)}</bdi></span>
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
      <CosmeticPreview kind="badge" badge={b} name={clean(name)} align="end">
        {#snippet trigger(p)}
          <button class="tile" type="button" {...p} aria-label="Preview badge: {clean(badgeName(b))}">
            <span class="value"><BadgeIcon badge={b} size={32} /><bdi>{clean(badgeName(b))}</bdi></span>
          </button>
        {/snippet}
      </CosmeticPreview>
    {:else}
      <p class="value none">No badge</p>
    {/if}
  </section>
</div>

<LoadGate source={owned} label="Loading cosmetics…">
  {#snippet children(c)}
    {#each [{ kind: 'badge' as const, list: c.badges, label: 'Badges' }, { kind: 'paint' as const, list: c.paints, label: 'Paints' }] as g (g.kind)}
      <section class="owned" aria-labelledby="sc-own-{g.kind}">
        <h2 id="sc-own-{g.kind}">{g.label} <span class="n">{count(g.list.length)}</span></h2>
        {#if g.list.length === 0}
          <p class="none">{g.kind === 'badge' ? 'No badges yet.' : 'No paints yet.'}</p>
        {:else}
          <ul class="grid">
            {#each g.list as item (item.id)}
              <li>
                {#if g.kind === 'badge'}
                  {@const b = item as NonNullable<typeof look.badge>}
                  <CosmeticPreview kind="badge" badge={b} name={clean(name)} align="end">
                    {#snippet trigger(p)}
                      <button class="tile row" type="button" {...p} aria-label="Preview badge: {clean(badgeName(b))}">
                        <BadgeIcon badge={b} size={28} /><bdi class="lb">{clean(badgeName(b))}</bdi>
                      </button>
                    {/snippet}
                  </CosmeticPreview>
                {:else}
                  {@const pt = item as NonNullable<typeof look.paint>}
                  <CosmeticPreview kind="paint" paint={pt} name={clean(name)} align="end">
                    {#snippet trigger(p)}
                      <button class="tile row" type="button" {...p} aria-label="Preview paint: {clean(pt.name)}">
                        <span class="lb paint"><PaintedName name={clean(pt.name)} paint={pt} /></span>
                      </button>
                    {/snippet}
                  </CosmeticPreview>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  {/snippet}
</LoadGate>

<style>
  .shown { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(280px, 100%), 1fr)); gap: 12px; }
  .panel { display: grid; align-content: start; gap: 8px; min-height: 112px; padding: 14px 16px 16px; background: var(--surface);
    border: 1px solid var(--border); border-radius: var(--radius-card); }
  /* The pop-root the preview wraps its trigger in fills the panel's width. */
  .panel > :global(.pop-root) { display: flex; min-width: 0; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; }
  .tile { position: relative; display: grid; grid-template-columns: minmax(0, 1fr); align-items: center; width: 100%; min-width: 0; min-height: 44px; margin: 0 -8px; padding: 4px 8px;
    border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; transition: background-color var(--fast); }
  .tile:active { opacity: .6; transition: none; }
  .tile:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 0; }
  @media (hover: hover) { .tile:hover { background: var(--surface-hover); } }
  .value { display: flex; align-items: center; gap: 10px; min-height: 36px; margin: 0; min-width: 0; font-size: var(--t-ui); font-weight: 600; }
  .value > bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .value.paint { font-size: 20px; overflow-wrap: anywhere; }
  .none { color: var(--muted); font-weight: 500; }
  .owned { margin-top: 24px; }
  .owned h2 { display: flex; align-items: baseline; gap: 8px; margin: 0 0 8px; }
  .owned .n { font-family: var(--font-mono); font-size: 12px; font-weight: 500; color: var(--muted); font-variant-numeric: tabular-nums; }
  .grid { display: grid; gap: 2px 8px; grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr)); margin: 0; padding: 0; list-style: none; }
  .grid > li > :global(.pop-root) { display: flex; min-width: 0; }
  .row { display: flex; align-items: center; gap: 10px; margin: 0; padding: 4px 10px; font-size: var(--t-ui); font-weight: 500; }
  .row :global(img) { flex: none; }
  .lb { min-width: 0; overflow: hidden; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; line-height: 1.3; }
  .lb.paint { font-weight: 600; }
  .sub { grid-column: 1; margin: 0; font-size: var(--t-fine); color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
