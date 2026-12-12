<script lang="ts">
  import { platformLabel } from '$lib/shell/account';
  // The Channels tab (the emote page's first tab): the channels with the emote in their active
  // set, most recently added first, 24 to a page: avatar, name and platform, then the set it is in
  // (and the name it has there when renamed) and when it was added. The first page comes with
  // the page (null when it didn't load: asked again here); the others are asked for when paged
  // to and kept. The pager sits in the tab bar, so this hands its state up (`pager`). Each name is
  // drawn in its account's paint (one request per page of 24, shared with the rest of the site).
  import { onMount } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import Avatar from '$lib/components/Avatar.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, wantLooks } from '$lib/cosmetics/store.svelte';
  import { clean, date } from '$lib/format';
  import { channelPage } from './data';
  import { CHANNEL_PAGE, rangeLabel, type EmoteChannel } from './emote-page';
  import type { PagerState } from './pager';

  type Props = { emoteId: string; name?: string; first: EmoteChannel[] | null; total: number | null; pager?: PagerState | null };
  let { emoteId, name = '', first, total, pager = $bindable(null) }: Props = $props();

  // svelte-ignore state_referenced_locally
  const pages = new SvelteMap<number, EmoteChannel[]>(first ? [[0, first]] : []);
  let at = $state(0);
  let busy = $state(false);
  /** The page that didn't load, to try again. */
  let failed = $state<number | null>(null);

  const rows = $derived(pages.get(at) ?? []);
  /** The names it has in that channel's set when any differs from its own (it can be there under several). */
  function asNames(c: EmoteChannel): string[] {
    const all = c.aliases?.length ? c.aliases : c.alias ? [c.alias] : [];
    return all.some((n) => n !== name) ? all.map((n) => clean(n)) : [];
  }
  $effect(() => wantLooks(rows.map((c) => c.accountId)));
  const last = $derived(total !== null ? Math.max(0, Math.ceil(total / CHANNEL_PAGE) - 1) : rows.length < CHANNEL_PAGE ? at : at + 1);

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
          range: rangeLabel(at * CHANNEL_PAGE, rows.length, total),
          prev: at > 0,
          next: at < last,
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
    {#each rows as c (c.platform + c.login)}
      <li>
        <a href="/channels/{c.platform.toLowerCase()}/{encodeURIComponent(c.login)}">
          <Avatar src={c.avatar} name={c.displayName} size={32} />
          <span class="who">
            <span class="top">
              <span class="name"><PaintedName name={c.displayName} paint={looks[c.accountId]?.paint} color={looks[c.accountId]?.nameColor} /></span>
              <span class="platform">{platformLabel(c.platform)}</span>
            </span>
            {#if c.setName}
              {@const as = asNames(c)}
              <span class="set" title="in {clean(c.setName)}{as.length ? ` as ${as.join(', ')}` : ''}">
                in <bdi>{clean(c.setName)}</bdi>{#if as.length}<span class="alias">{' as '}<bdi>{as.join(', ')}</bdi></span>{/if}
              </span>
            {/if}
          </span>
          {#if c.addedAt}<time class="when" datetime={c.addedAt} title="Added {date(c.addedAt)}">{date(c.addedAt)}</time>{/if}
        </a>
      </li>
    {/each}
  </ul>
{/if}

<style>
  p { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 4px 12px;
    transition: opacity var(--fast); }
  ul.busy { opacity: .6; }
  a { display: flex; align-items: center; gap: 10px; min-height: 52px; padding: 6px 10px; border: 1px solid transparent;
    border-radius: var(--radius-btn); color: var(--text); transition: background-color var(--fast), border-color var(--fast); }
  .who { flex: 1; display: grid; gap: 1px; min-width: 0; }
  .top { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
  .name { flex: 0 1 auto; display: flex; min-width: 0; font-size: var(--t-ui); font-weight: 500; }
  .platform { flex: none; font-size: var(--t-label); color: var(--muted); }
  .set { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-fine); color: var(--muted); }
  .set bdi { color: var(--text); }
  .when { flex: none; font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .empty { padding: 8px 0; color: var(--muted); font-size: var(--t-small); }
  @media (hover: hover) { a:hover { background: var(--row-hover); border-color: var(--border); } }
  @media (max-width: 479.98px) { ul { grid-template-columns: minmax(0, 1fr); } }
</style>
