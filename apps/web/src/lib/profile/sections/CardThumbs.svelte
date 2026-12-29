<script lang="ts">
  // The pictures on a set's card: those that came with it (`emotes`), else the set's first ones, asked for once the
  // card is on the page. Until they are here, and when they can't be read, the slots stay empty squares (EmoteThumbs).
  import type { Picture } from '$lib/emote';
  import { firstEmotesOf } from '../data.svelte';
  import EmoteThumbs from './EmoteThumbs.svelte';

  type Props = { id: string; emotes: Picture[] | null; used: number; capacity: number };
  let { id, emotes, used, capacity }: Props = $props();
  let first = $state.raw<Picture[]>([]);
  $effect(() => {
    if (emotes || !used) return;
    let gone = false;
    firstEmotesOf(id).then(
      (list) => {
        if (!gone) first = list;
      },
      () => {},
    );
    return () => (gone = true);
  });
</script>

<EmoteThumbs emotes={emotes ?? (used ? first : [])} {capacity} />
