<script lang="ts">
  // /help, "How do I use emote modifiers?": the modifier table with a live example of each, drawn
  // with ModifiedText on a real emote. The table is the site's copy until the API's answers
  // (`emoteModifiers`), so the prerendered page already has it; the examples' space is reserved
  // so nothing jumps when the emote arrives. No emote (the API is down): the code alone.
  import { onMount } from 'svelte';
  import { gqlPublic } from '$lib/api';
  import type { Picture } from '$lib/emote';
  import ModifiedText from '$lib/emotes/ModifiedText.svelte';
  import { EFFECTS, MODIFIERS, type Modifier } from '$lib/emotes/modifiers';
  import { EMOTE_MODIFIERS } from '$lib/queries';

  type Example = { name: string; picture: Picture };
  // The emotes the examples show: Sipin, and Well under it in the Over example. If one is gone
  // (deleted, or the API leaves it out), the first plain still emotes stand in.
  const FEATURED = ['120874614065725440', '120874611263930368'] as const;
  let table = $state<readonly Modifier[]>(MODIFIERS);
  let base = $state<Example | null>(null);
  let under = $state<Example | null>(null);
  let failed = $state(false);

  onMount(() => {
    let live = true;
    gqlPublic(EMOTE_MODIFIERS, { ids: [...FEATURED], perPage: 24 })
      .then((r) => {
        if (!live) return;
        if (r.emoteModifiers.length) table = r.emoteModifiers;
        // Square, plain emotes with simple names read best in the examples.
        const plain = (e: (typeof r.featured)[number]) => !e.flags.wide && !e.flags.zeroWidth && /^[A-Za-z0-9_]+$/.test(e.name);
        const chosen = FEATURED.map((id) => r.featured.find((e) => e.id === id)).filter((e): e is (typeof r.featured)[number] => e !== undefined && plain(e));
        const spare = r.searchEmotes.items.filter((e) => plain(e) && !chosen.some((c) => c.name === e.name));
        const fit = [...chosen, ...spare];
        base = fit[0] ? { name: fit[0].name, picture: fit[0] } : null;
        under = fit[1] ? { name: fit[1].name, picture: fit[1] } : null;
        failed = !base;
      })
      .catch(() => live && (failed = true));
    return () => (live = false);
  });

  const name = $derived(base?.name ?? 'KEKW');
  const emotes = $derived<Record<string, Picture>>(
    Object.fromEntries([base, under].filter((e): e is Example => !!e).map((e) => [e.name, e.picture])),
  );
  // Over needs an emote before it: the second emote under the first.
  const sample = (m: Modifier) => (m.code === 'o' && under ? `${under.name} ${name}+o+sm` : `${name}+${m.code}`);
  const combos = $derived([`${name}+w+f`, `${name}+t+g`, `${name}+sm+s`]);
</script>

{#snippet example(text: string)}
  {#if base}<ModifiedText {text} {emotes} />{:else}<span class="ph" class:failed aria-hidden={!failed}></span>{/if}
{/snippet}

<div class="mg">
  <table>
    <thead>
      <tr><th scope="col">Code</th><th scope="col">Name</th><th scope="col" class="effect">Effect</th><th scope="col">Example</th></tr>
    </thead>
    <tbody>
      {#each table as m (m.code)}
        <tr>
          <td><code>+{m.code}</code></td>
          <td>{m.name}{#if m.moving}<span class="moving">Moves</span>{/if}</td>
          <td class="effect">{EFFECTS[m.code] ?? ''}</td>
          <td class="ex"><span class="typed">{sample(m)}</span>{@render example(sample(m))}</td>
        </tr>
      {/each}
    </tbody>
  </table>

  <p class="label">Stacked</p>
  <ul class="combos">
    {#each combos as c (c)}<li><span class="typed">{c}</span>{@render example(c)}</li>{/each}
  </ul>
  <p class="note">Moving ones stay still when your system asks for reduced motion.</p>
</div>

<style>
  .mg { margin-top: 14px; }
  table { width: 100%; border-collapse: collapse; font-size: .87rem; }
  th { padding: 0 12px 8px 0; text-align: left; font-size: var(--text-label, .68rem); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); border-bottom: 1px solid var(--border); }
  td { padding: 8px 12px 8px 0; vertical-align: middle; border-bottom: 1px solid var(--border); color: var(--text); }
  td:first-child { width: 4.5rem; }
  code, .typed { font-family: var(--font-mono); font-size: .82em; font-variant-numeric: tabular-nums; }
  .moving { margin-left: 8px; font-size: var(--text-hint, .78rem); color: var(--muted); }
  .effect { color: var(--muted); }
  th.effect { color: var(--dim); }
  .ex, .combos li { display: flex; align-items: center; gap: 12px; min-height: 52px; }
  .typed { flex: 0 0 auto; min-width: 9.5rem; color: var(--muted); overflow-wrap: anywhere; }
  .ph { display: inline-block; width: 28px; height: 28px; border-radius: 3px; background: var(--surface); }
  .ph.failed { display: none; }
  .label { margin: 20px 0 4px; font-size: var(--text-label, .68rem); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .combos { margin: 0; padding: 0; list-style: none; }
  .combos li { border-bottom: 1px solid var(--border); }
  .note { margin: 10px 0 0; font-size: var(--text-hint, .78rem); color: var(--muted); }
  @media (max-width: 639.98px) {
    .effect { display: none; }
    .typed { min-width: 0; }
  }
</style>
