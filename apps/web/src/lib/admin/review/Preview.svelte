<script lang="ts">
  // An upload the way chat shows it: every size chat uses (1x to 4x, at its real size, with
  // dimensions and weight) and one line of chat from its uploader, in their name paint (or role
  // colour), with the emote in it. Drawn on a dark and a light chat ground, each with that
  // theme's own tokens (a data-theme scope), so a reviewer sees both without switching themes.
  //   panel: the sizes once, on the page's ground, then the chat line on both grounds
  //   focus: one picture at a time: the sizes and the chat line on one ground, with a dark/light
  //   switch (remembered for the session), so the stage only ever holds this one emote
  import { ready, src } from '$lib/emote';
  import { bytes, clean } from '$lib/format';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import State from '$lib/components/State.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { sizes } from '../queue';

  type Props = { emote: EmoteFieldsFragment; layout?: 'panel' | 'focus' };
  let { emote: e, layout = 'panel' }: Props = $props();

  const files = $derived(sizes(e.files));
  const chatFile = $derived(files.find((f) => f.scale === 1) ?? files[0]);
  const GROUNDS = [
    { theme: 'dark', label: 'Dark chat' },
    { theme: 'light', label: 'Light chat' },
  ] as const;
  type Ground = (typeof GROUNDS)[number]['theme'];
  const GROUND_OPTIONS = [
    { value: 'dark' as Ground, label: 'Dark chat', icon: 'moon' as const },
    { value: 'light' as Ground, label: 'Light chat', icon: 'sun' as const },
  ];
  let ground = $state<Ground>(readGround());
  function readGround(): Ground {
    try { return sessionStorage.getItem('review.ground') === 'light' ? 'light' : 'dark'; } catch { return 'dark'; }
  }
  function setGround(g: Ground) {
    ground = g;
    try { sessionStorage.setItem('review.ground', g); } catch { /* private mode: not remembered */ }
  }
  const groundLabel = $derived(GROUNDS.find((g) => g.theme === ground)?.label ?? 'Dark chat');
</script>

{#snippet sizeRow()}
  <div class="sizes" style:grid-template-columns={files.map((f) => `minmax(0, ${Math.max(f.width, 72)}fr)`).join(' ')}>
    {#each files as f (f.name)}
      <figure class="size">
        <span class="pic"><img src={src(e, f.scale as 1 | 2 | 3 | 4)} width={f.width} height={f.height} style:max-width="min(100%, {f.width}px)" alt={f.scale === 4 ? clean(e.name) : ''} decoding="async" /></span>
        <figcaption><b>{f.scale}x</b><span class="mono">{f.width}×{f.height}</span><span class="mono">{bytes(f.size)}</span></figcaption>
      </figure>
    {/each}
  </div>
{/snippet}

{#snippet chatLine()}
  {#if chatFile}
    <p class="chat">
      <span class="sr-only">How it looks in chat: </span>
      <span class="who">{#if e.owner}<PaintedName accountId={e.owner.id} name={e.owner.displayName} badgeSize={16} />{:else}<bdi>unknown</bdi>{/if}<span class="colon" aria-hidden="true">:</span></span>
      <span>that ending</span><img class="inline" src={src(e, 1)} alt={clean(e.name)} height="28" style:aspect-ratio="{chatFile.width} / {chatFile.height}" /><span>again please</span>
    </p>
  {/if}
{/snippet}

<div class="preview {layout}">
  {#if !ready(e) || !files.length}
    <div class="wait"><State bare kind="loading" title="Processing files…" /></div>
  {:else if layout === 'focus'}
    <section class="ground" data-theme={ground} aria-label={groundLabel}>
      <div class="head"><span class="tag">{groundLabel}</span><Segmented label="Chat ground" size="s" height={28} iconOnly options={GROUND_OPTIONS} value={ground} onchange={setGround} /></div>
      {@render sizeRow()}
      {@render chatLine()}
    </section>
  {:else}
    <div class="frame">{@render sizeRow()}</div>
    <div class="lines">
      {#each GROUNDS as g (g.theme)}
        <div class="ground line" data-theme={g.theme}><span class="sr-only">{g.label}: </span>{@render chatLine()}</div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .preview { min-width: 0; container-type: inline-size; }
  .wait { display: grid; place-items: center; min-height: 160px; border: 1px solid var(--border); }
  .ground { background: var(--bg); color: var(--text); }
  .frame { border: 1px solid var(--border); background: var(--bg); }

  /* Every size on one baseline: cells sharing hairlines, the emote at its real size. */
  .sizes { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); }
  .size { display: grid; grid-template-rows: 1fr auto; justify-items: center; gap: 8px; min-width: 0; min-height: 156px; margin: 0; padding: 12px 6px 8px; }
  .size + .size { box-shadow: -1px 0 0 var(--border); }
  .size .pic { display: grid; grid-template-columns: minmax(0, 1fr); place-items: end center; min-width: 0; max-width: 100%; }
  .size img { display: block; max-width: 100%; height: auto; object-fit: contain; }
  figcaption { display: grid; justify-items: center; gap: 1px; font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  figcaption b { color: var(--text); font-weight: 700; }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; font-size: 11px; color: var(--dim); }

  .chat { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; min-height: 44px; margin: 0; padding: 8px 12px; font-size: var(--t-small); }
  .who { display: inline-flex; align-items: center; min-width: 0; max-width: 60%; font-weight: 700; }
  .colon { flex: none; color: var(--muted); font-weight: 400; }
  .inline { display: block; height: 28px; width: auto; }

  /* Panel: the chat line on both grounds, under the sizes. */
  .lines { display: grid; border: 1px solid var(--border); border-top: 0; }
  .line + .line { border-top: 1px solid var(--border); }

  /* Focus: one ground at a time, switched in its header. */
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 2px 6px 2px 0; border-bottom: 1px solid var(--border); }
  .head .tag { border-bottom: 0; }
  .focus .ground { display: grid; border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; }
  .focus .sizes { border-bottom: 1px solid var(--border); }
  .focus .size { min-height: clamp(260px, 46svh, 560px); }
  .tag { padding: 6px 12px; border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  @container (max-width: 640px) { .focus .size { min-height: 180px; } }
  @container (max-width: 420px) { .size { min-height: 120px; padding: 8px 2px 6px; } .mono { display: none; } }
</style>
