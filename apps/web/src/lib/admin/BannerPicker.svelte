<script lang="ts">
  // The event's banner: upload a new wide picture (stored as a paint picture, which takes wide
  // shapes) or pick one already used by a badge or paint, or none. `bannerId` is bound: the
  // picture's ID, '' for no banner. `busy` is bound too, so the form waits while a picture is made.
  import ImageUpload from '$lib/admin/ImageUpload.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import { safeUrl } from '$lib/cosmetics/paint';
  import AnimatedImg from '$lib/cosmetics/AnimatedImg.svelte';
  import { pickPaintFile } from '$lib/cosmetics/paintFile';
  import { avifSupported } from '$lib/avif-support';
  import type { Catalog } from '$lib/cosmetics/store.svelte';
  import { display } from '$lib/dpr.svelte';
  import { clean } from '$lib/format';
  import type { CosmeticImageFieldsFragment } from '$lib/gql/graphql';

  type Props = {
    bannerId?: string;
    busy?: boolean;
    /** The picture the event has now. */
    initial?: CosmeticImageFieldsFragment | null;
    catalog: Catalog | null;
    disabled?: boolean;
  };
  let { bannerId = $bindable(''), busy = $bindable(false), initial = null, catalog, disabled = false }: Props = $props();

  type Choice = { image: CosmeticImageFieldsFragment; label: string };
  // Each picture once, named for the badge or paint that uses it.
  const choices = $derived.by(() => {
    const seen = new Map<string, Choice>();
    for (const b of catalog?.badges.values() ?? []) if (b.image && !seen.has(b.image.id)) seen.set(b.image.id, { image: b.image, label: badgeName(b) });
    for (const p of catalog?.paints.values() ?? []) if (p.image && !seen.has(p.image.id)) seen.set(p.image.id, { image: p.image, label: p.name });
    if (initial && !seen.has(initial.id)) seen.set(initial.id, { image: initial, label: 'Current banner' });
    return [...seen.values()];
  });
  const chosen = $derived(choices.find((c) => c.image.id === bannerId)?.image ?? null);
  // A new pick from the list replaces what the upload field shows.
  let reset = $state(0);
  let uploaded = $state('');
  $effect(() => {
    if (uploaded) bannerId = uploaded;
  });

  function pick(id: string) {
    if (disabled) return;
    bannerId = id;
    uploaded = '';
    reset += 1;
  }

  const avif = avifSupported();
  const src = (img: CosmeticImageFieldsFragment, still: boolean) => {
    const name = img.ready ? pickPaintFile(img, still, { height: 40, width: 120, dpr: display.dpr }, false, avif) : null;
    return name ? safeUrl(`${img.host.replace(/\/+$/, '')}/${name}`) : null;
  };
</script>

<div class="banner">
  {#if !disabled}
    {#key reset}
      <ImageUpload kind="paint" label="Banner picture" bind:imageId={uploaded} bind:busy current={chosen} />
    {/key}
  {/if}
  <fieldset class="list">
    <legend class="ui-label">{disabled ? 'Banner' : 'Or use a picture already in use'}</legend>
    <ul>
      <li>
        <label class="opt" class:on={!bannerId}>
          <input type="radio" name="banner" checked={!bannerId} {disabled} onchange={() => pick('')} />
          <span class="none-box" aria-hidden="true"></span><span class="lb">No banner</span>
        </label>
      </li>
      {#each choices as c (c.image.id)}
        {@const url = src(c.image, true)}
        <li>
          <label class="opt" class:on={bannerId === c.image.id}>
            <input type="radio" name="banner" checked={bannerId === c.image.id} {disabled} onchange={() => pick(c.image.id)} />
            <span class="thumb" aria-hidden="true">{#if url}<AnimatedImg still={url} animated={c.image.animated ? src(c.image, false) : null} />{/if}</span><span class="lb"><bdi>{clean(c.label)}</bdi></span>
          </label>
        </li>
      {/each}
    </ul>
  </fieldset>
</div>

<style>
  .banner { display: grid; gap: 12px; min-width: 0; }
  .list { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; margin-bottom: 6px; }
  ul { list-style: none; margin: 0; padding: 0; max-height: 220px; overflow-y: auto; overscroll-behavior: contain; border: 1px solid var(--border); border-radius: var(--radius); }
  .opt { display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 4px 10px; cursor: pointer; font-size: var(--t-small); color: var(--muted); }
  .opt input { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--primary); }
  .opt.on { color: var(--text); font-weight: 700; }
  .opt:has(input:focus-visible) { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .opt:has(input:disabled) { cursor: default; }
  .thumb, .none-box { flex: none; width: 90px; height: 30px; border-radius: var(--radius); background: var(--elevated-2); overflow: hidden; }
  .thumb :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .lb { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (hover: hover) { .opt:hover { background: var(--row-hover); color: var(--text); } }
</style>
