<script lang="ts">
  // A line of chat text with emotes and their modifiers (`KEKW+w+f`), by the rules in
  // modifiers.ts: words `emotes` knows become emotes at chat height, modified ones get the
  // classes modifiers.css draws, Over stacks on the emote before it. The tooltip is the emote's
  // name plus a line with the modifier names. Moving modifiers stop under reduced motion.
  //   <ModifiedText text="KEKW+w gg" emotes={{ KEKW: picture }} />
  import './modifiers.css';
  import { size, src, srcset, type Picture } from '$lib/emote';
  import { reducedMotion } from '$lib/media.svelte';
  import { classesOf, MODIFIERS, tokenize, type Modifier, type ModifierMode } from './modifiers';

  type Props = {
    text: string;
    emotes: Record<string, Picture>;
    mode?: ModifierMode;
    table?: readonly Modifier[];
    /** The emote height in the line, in px. */
    height?: number;
  };
  let { text, emotes, mode = 'ALL', table = MODIFIERS, height = 28 }: Props = $props();

  const tokens = $derived(
    tokenize(text, (n) => (Object.hasOwn(emotes, n) ? emotes[n] : undefined), { mode, reducedMotion: reducedMotion.matches, table }),
  );

  const dims = (e: Picture) => {
    const s = size(e);
    return `--ew: ${Math.round((s.width * height) / s.height)}px; --eh: ${height}px`;
  };
  const tip = (base: string, names: string) => (names ? `${base}\n${names}` : base);
</script>

{#snippet one(e: Picture, base: string, mods: Modifier[], names: string, over = false)}
  <span class="mod {classesOf(mods)}" class:mod-over={over} style={dims(e)} title={tip(base, names)}>
    <img src={src(e, 1)} srcset={srcset(e)} alt={base} draggable="false" />
  </span>
{/snippet}

<span class="mod-line">
  {#each tokens as t, i (i)}
    {#if t.kind === 'text'}{t.text}{:else if t.over.length}
      <span class="mod-stack">{@render one(t.emote, t.base, t.mods, t.names)}{#each t.over as o, j (j)}{@render one(o.emote, o.base, o.mods, o.names, true)}{/each}</span>
    {:else}{@render one(t.emote, t.base, t.mods, t.names)}{/if}
  {/each}
</span>

<style>
  .mod-line { line-height: 32px; overflow-wrap: anywhere; }
  .mod-line :global(img) { user-select: none; }
</style>
