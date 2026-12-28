<script lang="ts">
  // The Cosmetics page's cyex deck side (ADR 0064): the same panels and tiles as the cyex.tv side,
  // with cyex deck's own cosmetics. "Badge" is a radio group of the owned one-time badges, None
  // first, saved at once; a refusal puts the old pick back with cyex deck's own message. "cyex
  // Plus" is status only: the picture and the plan are managed on cyex.app. It acts for one of the
  // account's linked Twitch accounts (cyex.tv vouches for it, no sign-in to cyex deck); with more
  // than one, the parent's picker says which, and mounts this again for another.
  import { gql, linkUrl } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import State from '$lib/components/State.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import { clean } from '$lib/format';
  import type { DeckCosmeticsFieldsFragment } from '$lib/gql/graphql';
  import { MY_DECK_COSMETICS, PICK_DECK_BADGE } from '$lib/queries';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail } from '$lib/tool/notices.svelte';
  import { deckBadge, DECK_PLUS, DECK_STORE, plusLine } from './deck';
  import PickFind from './PickFind.svelte';
  import PickPanel from './PickPanel.svelte';
  import PickTile from './PickTile.svelte';

  type Props = {
    /** The Twitch user ID to act for (one of the account's own), or null when none is linked. */
    twitchId: string | null;
    /** The name chat shows. */
    name: string;
  };
  let { twitchId, name }: Props = $props();

  /** Badges from this many on have a search. */
  const SEARCH_FROM = 6;
  const owner = $derived(clean(name));
  let find = $state('');
  let saving = $state(false);
  const L = loader(async ({ fetch }): Promise<DeckCosmeticsFieldsFragment | null> => (twitchId ? (await gql(MY_DECK_COSMETICS, { twitchId }, fetch)).myDeckCosmetics : null));

  async function pick(id: string | null) {
    const before = L.data;
    if (!before || !twitchId || saving || before.picked === id) return;
    L.set({ ...before, picked: id });
    saving = true;
    try {
      const got = (await gql(PICK_DECK_BADGE, { twitchId, badge: id })).pickDeckBadge;
      if (got) L.set(got);
    } catch (e) {
      L.set(before);
      fail(e);
    } finally {
      saving = false;
    }
  }

  const back = () => (typeof location === 'undefined' ? '/' : location.pathname + location.search);
</script>

{#if !twitchId}
  <State title="Connect Twitch to wear cyex deck badges.">
    They belong to a Twitch account.
    {#snippet actions()}<a class="btn btn-s btn-primary" href={linkUrl('twitch', back())}><Icon name="twitch" size={16} />Connect Twitch</a>{/snippet}
  </State>
{:else if L.data}
  {@const view = L.data}
  {@const all = view.badges.map(deckBadge)}
  {@const badges = all.filter((b) => b.name.toLowerCase().includes(find.trim().toLowerCase()))}
  {#if all.length}<p class="hint">Click one to wear it. Press and hold it to preview<span class="kb">{' '}(Shift+Enter on a keyboard)</span>.</p>{/if}
  <PickPanel id="deck-badge-h" title="Badge">
    {#snippet aside()}
      {#if all.length >= SEARCH_FROM}<div class="tools"><div class="seek"><PickFind label="badges" bind:value={find} /></div></div>{/if}
    {/snippet}
    {#if !all.length}
      <State bare title="No cyex deck badges yet.">Get a founder or Prism badge in <a href={DECK_STORE} target="_blank" rel="noopener noreferrer">the cyex deck store</a>.</State>
    {:else}
      <div class="opts" role="radiogroup" aria-labelledby="deck-badge-h" aria-busy={saving}>
        {#if !find.trim()}<PickTile kind="badge" item={null} {owner} mine on={!view.picked} locked={false} busy={saving} why="" onchoose={(id) => void pick(id)} />{/if}
        {#each badges as b (b.id)}
          <PickTile kind="badge" item={b} {owner} mine on={view.picked === b.id} locked={false} busy={saving} why="" onchoose={(id) => void pick(id)} />
        {:else}
          <p class="none">No badge matches “{find.trim()}”.</p>
        {/each}
      </div>
    {/if}
  </PickPanel>

  <PickPanel id="deck-plus-h" title="cyex Plus">
    <div class="plus">
      <span class="pic">
        {#if view.plus.live.length}
          <BadgeIcon badge={deckBadge({ id: 'custom', title: 'cyex Plus', number: null, images: view.plus.live, animatedImages: [] })} size={48} />
        {:else}<Icon name={view.plus.active ? 'badge' : 'lock'} size={24} />{/if}
      </span>
      <span class="txt">
        <b>{view.plus.active ? plusLine(view.plus) : 'Your own badge'}</b>
        <span>{view.plus.active ? 'Change the picture or the plan on cyex.app.' : 'Only with cyex Plus.'}</span>
      </span>
      <a class="btn btn-s" href={view.plus.active ? DECK_PLUS : DECK_STORE} target="_blank" rel="noopener noreferrer">{view.plus.active ? 'Manage on cyex.app' : 'Get it on cyex.app'}<Icon name="arrow-up-right" size={15} /></a>
    </div>
  </PickPanel>
{:else if L.error}
  <State kind="error" title={L.error}>
    {#snippet actions()}<button type="button" class="btn btn-s" disabled={L.loading} onclick={() => void L.reload()}>{L.loading ? 'Trying…' : 'Try again'}</button>{/snippet}
  </State>
{:else}
  <State kind="loading" title="Loading cosmetics…" />
{/if}

<style>
  .hint { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); }
  @media (pointer: coarse) { .kb { display: none; } }
  /* As tall as a badge tile, its picture where the tiles have theirs. */
  .plus { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; min-height: 68px; padding: 4px 10px; font-size: var(--t-small); }
  .pic { flex: none; display: grid; place-items: center; width: 48px; height: 48px; color: var(--dim); }
  .txt { flex: 1 1 180px; display: grid; gap: 2px; min-width: 0; color: var(--muted); }
  .txt b { color: var(--text); font-weight: 600; }
</style>
