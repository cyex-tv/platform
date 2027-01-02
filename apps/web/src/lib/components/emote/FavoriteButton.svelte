<script lang="ts">
  // The heart: this emote in your favorites, or not. Signed out it leads to sign-in. One box in
  // every state, so nothing around it moves.
  import { page } from '$app/state';
  import { favoriteKey, favorites } from '$lib/favorites/store.svelte';
  import { session } from '$lib/tool/session.svelte';
  import IconButton from '../IconButton.svelte';

  let { emoteId }: { emoteId: string } = $props();

  const key = $derived(favoriteKey(emoteId));
  const signedIn = $derived(!!session.me && !session.ended);
  const signedOut = $derived(session.ended || (session.known && !session.failed && !session.me));
  const on = $derived(signedIn && favorites.has(key));
  $effect(() => favorites.ensure());
</script>

<span class="fav" class:on>
  {#if signedOut}
    <IconButton label="Sign in to favorite" icon="heart" variant="outline" tip="bottom-end" href="/signin?back={encodeURIComponent(page.url.pathname)}" />
  {:else}
    <IconButton label="Favorite" icon="heart" variant="outline" tip="bottom-end" pressed={on} disabled={!signedIn} onclick={() => void favorites.set(key, !on)} />
  {/if}
</span>

<style>
  .fav { flex: none; display: inline-flex; }
  .on :global(.icon) { fill: currentColor; }
</style>
