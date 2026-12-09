<script lang="ts">
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import type { Picture } from '$lib/emote';

  let { emote }: { emote: Picture } = $props();
</script>

<a href="/emotes/x"><EmotePicture {emote} /></a>
