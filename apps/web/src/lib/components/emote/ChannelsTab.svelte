<script lang="ts">
  // The Channels tab (the emote page's first tab): the people with the emote in their
  // channel's active set, each once, by role and then the most recently added, 24 to a page: avatar, name and the
  // logo of each platform it is active on (a link to that channel), then the set it is in (and the
  // name it has there when renamed) and when it was added. The first page comes with
  // the page (null when it didn't load: asked again here); the others are asked for when paged
  // to and kept. The pager sits in the tab bar, so this hands its state up (`pager`). Each name is
  // drawn in its account's paint (one request per page of 24, shared with the rest of the site).
  import { onMount } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, wantLooks } from '$lib/cosmetics/store.svelte';
  import { clean, date } from '$lib/format';
  import { platformIcon, platformName } from '$lib/shell/account';
  import { channelPage } from './data';
  import { CHANNEL_PAGE, rangeLabel, type AlsoIn, type EmoteChannel } from './emote-page';
  import type { PagerState } from './pager';

  type Props = { emoteId: string; name?: string; first: EmoteChannel[] | null; pager?: PagerState | null };
  let { emoteId, name = '', first, pager = $bindable(null) }: Props = $props();

  // svelte-ignore state_referenced_locally
  const pages = new SvelteMap<number, EmoteChannel[]>(first ? [[0, first]] : []);
  let at = $state(0);
  let busy = $state(false);
  /** The page that didn't load, to try again. */
  let failed = $state<number | null>(null);

  // A page is asked for with one more than it shows: that one says there is a next page.
  const got = $derived(pages.get(at) ?? []);
  const rows = $derived(got.slice(0, CHANNEL_PAGE));
  /** The names it has in that channel's set when any differs from its own (it can be there under several). */
  function asNames(c: AlsoIn): string[] {
    const all = c.aliases?.length ? c.aliases : c.alias ? [c.alias] : [];
    return all.some((n) => n !== name) ? all.map((n) => clean(n)) : [];
  }
  /** Their channels with it, Twitch first. */
  const channelsOf = (c: EmoteChannel): AlsoIn[] => [c, ...(c.also ?? [])].sort((a, b) => b.platform.localeCompare(a.platform));
  /** The sets it is in there, each once: `Main`, or `Main as yawn`. */
  function setsOf(c: EmoteChannel): { name: string; as: string[] }[] {
    const all = [c, ...(c.also ?? [])].filter((u) => u.setName);
    return all.filter((u, i) => all.findIndex((x) => x.setId === u.setId) === i).map((u) => ({ name: clean(u.setName!), as: asNames(u) }));
  }
  const href = (c: AlsoIn) => `/channels/${c.platform.toLowerCase()}/${encodeURIComponent(c.login)}`;
  $effect(() => wantLooks(rows.map((c) => c.accountId)));

  async function go(to: number) {
    if (busy || to < 0) return;
    failed = null;
    if (!pages.has(to)) {
      busy = true;
      try {
        pages.set(to, await channelPage(emoteId, to * CHANNEL_PAGE));
      } catch {
        failed = to;
        return;
      } finally {
        busy = false;
      }
    }
    at = to;
  }
  // The first page didn't come with the page: ask for it now.
  onMount(() => {
    if (!pages.has(0)) void go(0);
  });

  $effect(() => {
    pager = rows.length
      ? {
          range: rangeLabel(at * CHANNEL_PAGE, rows.length),
          prev: at > 0,
          next: got.length > CHANNEL_PAGE,
          busy,
          onprev: () => go(at - 1),
          onnext: () => go(at + 1),
        }
      : null;
  });
</script>

{#if failed !== null && !rows.length}
  <Problem cause="server" onretry={() => failed !== null && go(failed)} home={{ href: '/search', label: 'Browse emotes' }} />
{:else if !pages.has(at)}
  <State kind="loading" title="Loading channels…" />
{:else if rows.length === 0}
  <p class="empty">No channels are using this emote yet.</p>
{:else}
  <ul class:busy data-testid="emote-channels">
    {#each rows as c (c.accountId)}
      {@const sets = setsOf(c)}
      <li>
        <Avatar src={c.avatar} name={c.displayName} size={32} />
        <div class="who">
          <div class="top">
            <a class="name" href={href(c)}><PaintedName name={c.displayName} paint={looks[c.accountId]?.paint} font={looks[c.accountId]?.fontId} color={looks[c.accountId]?.nameColor} /></a>
            <span class="platforms">
              {#each channelsOf(c) as ch (ch.platform + ch.login)}
                <a class="platform" href={href(ch)} title="{platformName(ch.platform)}: {ch.login}" aria-label="{platformName(ch.platform)}: {ch.login}"><Icon name={platformIcon(ch.platform)} size={14} /></a>
              {/each}
            </span>
          </div>
          {#if sets.length}
            <span class="set" title="in {sets.map((s) => s.name + (s.as.length ? ` as ${s.as.join(', ')}` : '')).join(' and ')}">
              in {#each sets as s, i}{i ? ' and ' : ''}<bdi>{s.name}</bdi>{#if s.as.length}{' as '}<bdi>{s.as.join(', ')}</bdi>{/if}{/each}
            </span>
          {/if}
        </div>
        {#if c.addedAt}<time class="when" datetime={c.addedAt} title="Added {date(c.addedAt)}">{date(c.addedAt)}</time>{/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  p { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 4px 12px;
    transition: opacity var(--fast); }
  ul.busy { opacity: .6; }
  /* The whole row opens the channel (the name's link reaches over it); each logo opens its own. */
  li { position: relative; display: flex; align-items: center; gap: 10px; min-height: 52px; padding: 6px 10px; border: 1px solid transparent;
    border-radius: var(--radius-btn); color: var(--text); transition: background-color var(--fast), border-color var(--fast); }
  .who { flex: 1; display: grid; gap: 1px; min-width: 0; }
  .top { display: flex; align-items: center; gap: 2px; min-width: 0; }
  .name { flex: 0 1 auto; display: flex; min-width: 0; color: inherit; font-size: var(--t-ui); font-weight: 500; }
  .name::after { content: ''; position: absolute; inset: 0; border-radius: var(--radius-btn); }
  .name:focus-visible { outline: none; }
  .name:focus-visible::after { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .platforms { flex: none; display: flex; }
  .platform { position: relative; z-index: 1; display: grid; place-items: center; width: 24px; height: 24px; margin: -2px 0; border-radius: var(--radius-btn); color: var(--muted); }
  .set { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .set bdi { color: var(--text); }
  .when { flex: none; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .empty { padding: 8px 0; color: var(--muted); font-size: var(--t-small); }
  @media (hover: hover) { li:hover { background: var(--row-hover); border-color: var(--border); } .platform:hover { color: var(--text); } }
  @media (max-width: 479.98px) { ul { grid-template-columns: minmax(0, 1fr); } }
</style>
