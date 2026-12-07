<script lang="ts">
  // A picture that is a still frame first and moves once its animation has loaded, while on screen
  // (see ./anim.svelte). For the places that draw a made file directly; none under reduced motion.
  import { playback } from './anim.svelte';
  import { reduced } from './reduced.svelte';

  type Props = { still: string; animated?: string | null; alt?: string };
  let { still, animated = null, alt = '' }: Props = $props();

  let img = $state<HTMLImageElement>();
  const play = playback(() => img, () => (reduced.on || animated === still ? null : animated));
</script>

<img bind:this={img} src={play.url ?? still} {alt} loading="lazy" decoding="async" />
