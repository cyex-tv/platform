<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // The emotes chat shows right now, for everyone (owner rule 2026/12/02: the first public tab, and
  // where search and the old channel pages land): each channel's active set (Twitch and Kick can
  // differ; `?c=kick` picks one when there are two). A set can hold 1.000 emotes: they show
  // EMOTES_STEP at a time, with "Show more", and a filter by name. Managers get Open set, and the
  // ones who may pick the set get Change set (the header's set button opens the same pop-up).
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import Capacity from '$lib/components/Capacity.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { gql } from '$lib/api';
  import { clean } from '$lib/format';
  import { PUBLIC_SET } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { activeHref, channelsOf, pickChannel, platformParam, type ProfileChannels } from '../active';
  import { EMOTES_STEP, moreText, shown, showing } from '../scale';

  let { accountId, mine, profile, name, canEdit = false, onswap }: {
    accountId: string;
    mine: boolean;
    profile: ProfileChannels | null;
    name: string;
    canEdit?: boolean;
    /** Opens the set picker; only for viewers who may pick the channel's set. */
    onswap?: (platform: string) => void;
  } = $props();

  const chans = $derived(channelsOf(profile));
  const chan = $derived(pickChannel(chans, page.url.searchParams));
  const setId = $derived(chan?.set?.id ?? null);
  const L = loader(async ({ fetch }) => (setId ? (await gql(PUBLIC_SET, { id: setId }, fetch)).set : null));
  let steps = $state(1);
  let filter = $state('');
  const needle = $derived(filter.trim().toLowerCase());
  $effect(() => {
    void setId;
    void needle;
    steps = 1;
  });
  const who = $derived(mine ? 'you' : name);
</script>

<PageHead title="Active emotes">
  {#snippet line()}
    {#if chan?.set}
      <bdi>{clean(chan.set.name)}</bdi>{#if L.data}{' · '}<Capacity used={L.data.emotes.length} capacity={L.data.capacity} />{/if}{' · '}shown in {platformLabel(chan.platform)} chat
    {:else if chan}
      No set is active in {platformLabel(chan.platform)} chat.
    {:else}
      Emotes currently active in chat.
    {/if}
  {/snippet}
  {#snippet actions()}
    {#if chans.length > 1}
      <Segmented label="Channel" size="s" options={chans.map((c) => ({ value: c.platform, label: platformLabel(c.platform), icon: platformParam(c.platform) }))}
        value={chan?.platform ?? 'TWITCH'} onchange={(v) => goto(activeHref(accountId, v), { replaceState: true, noScroll: true, keepFocus: true })} />
    {:else if chan}
      <span class="platform"><Icon name={platformParam(chan.platform)} size={15} />{platformLabel(chan.platform)}</span>
    {/if}
    {#if onswap && chan}<button class="btn btn-s" type="button" onclick={() => onswap?.(chan.platform)}><Icon name="layers" size={15} />Change set</button>{/if}
    {#if canEdit && chan?.set}<a class="btn btn-s" href="/sets/{chan.set.id}"><Icon name="folder" size={15} />Open set</a>{/if}
  {/snippet}
</PageHead>

{#if !chan}
  <State title="No channel yet.">
    A channel appears once {mine ? 'you sign' : 'they sign'} in with Twitch or Kick.
  </State>
{:else if !chan.set}
  <State title="No active set.">
    {#if onswap}Pick a set and its emotes show in {platformLabel(chan.platform)} chat right away.{:else}{mine ? 'You haven’t' : `${name} hasn’t`} picked a set for this channel yet.{/if}
    {#snippet actions()}{#if onswap}<button class="btn btn-s btn-primary" type="button" onclick={() => onswap?.(chan.platform)}>Choose a set</button>{/if}{/snippet}
  </State>
{:else}
  <LoadGate source={L} label="Loading active emotes…">
    {#snippet children(set)}
      {#if !set || !set.emotes.length}
        <State title="This set is empty.">
          {#if canEdit}Add emotes to this set and they’ll appear in chat right away.{:else}{who === 'you' ? 'You haven’t' : `${who} hasn’t`} added any emotes to it yet.{/if}
          {#snippet actions()}{#if canEdit}<a class="btn btn-s btn-primary" href="/sets/{chan.set!.id}?tab=add">Add emotes</a>{:else}<a class="btn btn-s" href="/search">Browse emotes</a>{/if}{/snippet}
        </State>
      {:else}
        {@const items = set.emotes.filter((m) => !needle || m.name.toLowerCase().includes(needle))}
        {@const visible = items.slice(0, shown(items.length, steps, EMOTES_STEP))}
        {#if set.emotes.length > 12}
          <label class="find">
            <span class="sr-only">Filter active emotes</span>
            <Icon name="search" size={15} />
            <input class="ui-input" type="search" placeholder="Filter by name…" bind:value={filter} />
          </label>
        {/if}
        {#if !items.length}
          <State title="No emote matches.">Nothing in this set is called “{filter.trim()}”.</State>
        {:else}
          <EmoteGrid items={visible.map((m) => ({ ...m.emote, shownName: m.name !== m.emote.name ? m.name : undefined }))} eager={12} label="Active emotes" />
          {#if visible.length < items.length}
            <div class="more">
              <span class="ui-hint ui-num">{showing(visible.length, items.length)}</span>
              <button class="btn btn-s" type="button" onclick={() => steps++}>{moreText(visible.length, items.length, EMOTES_STEP)}</button>
            </div>
          {/if}
        {/if}
      {/if}
    {/snippet}
  </LoadGate>
{/if}

<style>
  .platform { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; }
  .more { display: grid; justify-items: center; gap: 10px; padding: 24px 0 8px; }
  .find { position: relative; display: flex; align-items: center; max-width: 320px; margin-bottom: 12px; color: var(--dim); }
  .find :global(svg) { position: absolute; left: 10px; pointer-events: none; }
  .find input { width: 100%; padding-left: 32px; }
</style>
