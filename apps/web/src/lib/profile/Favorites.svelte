<script lang="ts">
  // Your favorite emotes, under your own uploads. Private: only ever rendered for the signed-in
  // account's own list, which is also all the API answers with. cyex.tv emotes are tiles, read in
  // batches as they are shown; other platforms' keys are only counted. A stored key proves nothing
  // about access: `emotes(ids:)` leaves out what you may not open, and since it still answers staff
  // and editors, someone else's private or refused emote is dropped here too. A merged emote shows
  // as the one it was merged into, once.
  import { untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { gql } from '$lib/api';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import { favorites } from '$lib/favorites/store.svelte';
  import { count } from '$lib/format';
  import type { EmotesByIdsQuery } from '$lib/gql/graphql';
  import { EMOTES_BY_IDS } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { FAVORITES_STEP, moreText } from './scale';

  type Emote = EmotesByIdsQuery['emotes'][number];
  const PREFIX = 'cyextv:';

  const ids = $derived(favorites.keys.filter((k) => k.startsWith(PREFIX)).map((k) => k.slice(PREFIX.length)));
  const others = $derived(favorites.keys.length - ids.length);
  let steps = $state(1);
  const wanted = $derived(ids.slice(0, steps * FAVORITES_STEP));

  // By id; null is one that is gone.
  const known = new SvelteMap<string, Emote | null>();
  const pending = $derived(wanted.some((id) => !known.has(id)));
  const mayShow = (e: Emote) =>
    !e.deleted &&
    (e.owner?.id === session.me?.id || (!e.flags.private && e.visibility !== 'PRIVATE' && e.state !== 'REJECTED' && e.state !== 'TAKEN_DOWN'));
  const items = $derived.by(() => {
    const shown = new Map<string, Emote>();
    for (const id of wanted) {
      const e = known.get(id);
      if (!e || !mayShow(e)) continue;
      const to = e.mergedInto ?? e.id;
      shown.set(to, { ...e, id: to });
    }
    return [...shown.values()];
  });
  let failed = $state(false);
  let reading = false;

  async function fill() {
    if (reading) return;
    reading = true;
    try {
      for (;;) {
        // A step is also the most the API takes in one read.
        const batch = wanted.filter((id) => !known.has(id)).slice(0, FAVORITES_STEP);
        if (!batch.length) break;
        const { emotes } = await gql(EMOTES_BY_IDS, { ids: batch });
        const found = new Map(emotes.map((e) => [e.id, e]));
        for (const id of batch) known.set(id, found.get(id) ?? null);
      }
    } catch {
      failed = true;
    } finally {
      reading = false;
    }
  }

  $effect(() => favorites.ensure());
  $effect(() => {
    if (pending && !failed) untrack(() => void fill());
  });

  function retry() {
    if (favorites.failed) void favorites.load();
    failed = false;
  }
</script>

<div class="favorites">
  <Section title="Favorites" lead="Only you can see this list.">
    {#if favorites.failed || (failed && !items.length)}
      <Problem cause="server" level={2} onretry={retry} />
    {:else if !favorites.loaded || (pending && !items.length)}
      <EmoteGrid items={[]} loading skeletons={8} />
    {:else}
      {#if items.length}
        <EmoteGrid {items} menu label="Favorite emotes" />
      {:else if !others && wanted.length === ids.length}
        <State title="No favorites yet.">Add one with the heart on an emote’s page or in its menu.</State>
      {/if}
      {#if failed}
        <div class="more"><span class="ui-error" role="alert">Couldn’t load more favorites.</span><button class="btn btn-s" type="button" onclick={retry}>Try again</button></div>
      {:else if wanted.length < ids.length}
        <div class="more">
          <button class="btn btn-s" type="button" disabled={pending} onclick={() => steps++}>{moreText(wanted.length, ids.length, FAVORITES_STEP)}</button>
        </div>
      {/if}
      {#if others}<p class="others">{count(others)} from 7TV, BTTV, FFZ, Twitch and Kick, shown in the extension</p>{/if}
    {/if}
  </Section>
</div>

<style>
  .favorites { margin-top: 24px; border-top: 1px solid var(--border); }
  .more { display: grid; justify-items: center; gap: 10px; padding: 24px 0 8px; }
  .others { margin: 12px 0 0; color: var(--muted); font-size: var(--t-small); }
</style>
