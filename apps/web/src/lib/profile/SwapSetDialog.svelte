<script lang="ts">
  import { target as setTarget } from '$lib/components/browse/target.svelte';
  import { platformLabel } from '$lib/shell/account';
  // Picking a channel's active set from the profile (owner rule 2026/12/02, ADR 0048): every set
  // you may put on this channel, grouped by the account that owns it (the channel owner's first,
  // then yours, then the accounts you edit), each group opening and closing on its own. Activate
  // puts it in chat at once. Opened by the profile header's set button and the Active emotes tab's
  // Change set, for the owner, editors who may pick the set and staff with `channels.manage_any`.
  import { gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { clean, count } from '$lib/format';
  import type { ChannelActivatableSetsQuery, Platform } from '$lib/gql/graphql';
  import { CHANNEL, CHANNEL_ACTIVATABLE_SETS, UPDATE_CHANNEL } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { platformParam, type ProfileChannel } from './active';

  type Group = ChannelActivatableSetsQuery['channelActivatableSets'][number];
  let { name, channels, onchanged }: { name: string; channels: readonly ProfileChannel[]; onchanged: () => void } = $props();

  let dlg: Dialog;
  let platform = $state<Platform>('TWITCH');
  let separate = $state(true);
  let channelId = $state<string | null>(null);
  let activeId = $state<string | null>(null);
  let groups = $state<Group[] | null>(null);
  let problem = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let query = $state('');
  /** Groups closed by hand (by account id); the channel owner's and your own start open. */
  let closed = $state<Record<string, boolean>>({});
  let seq = 0;
  /** Bumped on every open and platform switch: the platform tag in the title replays its flash. */
  let flashes = $state(0);

  const chan = $derived(channels.find((c) => c.platform === platform) ?? channels[0]);

  export function open(p?: Platform) {
    platform = channels.some((c) => c.platform === p) ? p! : (channels[0]?.platform ?? 'TWITCH');
    query = '';
    closed = {};
    flashes++;
    dlg.open();
    void load();
  }

  async function load() {
    const mine = ++seq;
    groups = null;
    problem = null;
    const c = chan;
    if (!c) return;
    try {
      const ch = (await gql(CHANNEL, { platform: c.platform, login: c.login })).channelByLogin;
      if (mine !== seq) return;
      if (!ch) throw new Error('This channel isn’t on cyex.tv yet.');
      separate = ch.separateSets ?? true;
      channelId = ch.platformChannelId;
      activeId = ch.activeSetId ?? null;
      const got = (await gql(CHANNEL_ACTIVATABLE_SETS, { platform: c.platform, id: ch.platformChannelId })).channelActivatableSets;
      if (mine !== seq) return;
      groups = got;
      // Beyond the first two (the owner's and yours), accounts start closed when there are many.
      if (got.length > 3) closed = Object.fromEntries(got.slice(2).map((g) => [g.account.id, true]));
    } catch (e) {
      if (mine === seq) problem = e instanceof Error && e.message ? e.message : 'Couldn’t load the sets.';
    }
  }

  async function activate(id: string, setName: string) {
    if (!channelId || busy) return;
    busy = id;
    try {
      const r = (await gql(UPDATE_CHANNEL, { platform, id: channelId, input: { activeSetId: id } })).updateChannelSettings;
      activeId = r.activeSetId ?? null;
      if (setTarget.sets) void setTarget.refresh();
      notify(`${clean(setName)} is now active in ${channels.length > 1 && !separate ? 'all linked channels' : platformLabel(platform) + ' chat'}.`);
      onchanged();
      dlg.close();
    } catch (e) {
      notify(e instanceof Error && e.message ? e.message : 'Couldn’t change the set.', true);
    } finally {
      busy = null;
    }
  }

  const needle = $derived(query.trim().toLowerCase());
  const shown = $derived((groups ?? []).map((g) => ({ ...g, sets: needle ? g.sets.filter((s) => s.name.toLowerCase().includes(needle)) : g.sets })).filter((g) => g.sets.length));
  const total = $derived((groups ?? []).reduce((n, g) => n + g.sets.length, 0));
  const VIS: Record<string, string> = { LISTED: 'Listed', UNLISTED: 'Unlisted', PRIVATE: 'Private' };
</script>

<Dialog bind:this={dlg} class="swap-dialog" busy={!!busy} wide>
  {#snippet heading()}
    <span class="ttl"><span class="tx">Active set · <bdi>{name}</bdi></span>
    <!-- Which platform's chat this changes, so nobody swaps the wrong one: it flashes as the pop-up opens. -->
    {#if chan}{#key flashes}<span class="plat" title="Changes the set in {channels.length > 1 && !separate ? 'every linked channel' : platformLabel(chan.platform) + ' chat'}"><Icon name={channels.length > 1 && !separate ? 'link' : platformParam(chan.platform)} size={14} />{channels.length > 1 && !separate ? 'All platforms' : platformLabel(chan.platform)}</span>{/key}{/if}</span>
  {/snippet}
  <div class="top">
    {#if channels.length > 1 && !separate}
      <p class="ui-hint">Changes apply to Twitch and Kick. Set them apart on the <a href="/me/settings/dashboard">channel dashboard</a>.</p>
    {:else if channels.length > 1}
      <Segmented label="Channel" size="s" options={channels.map((c) => ({ value: c.platform, label: platformLabel(c.platform), icon: platformParam(c.platform) }))}
        value={platform} onchange={(v) => ((platform = v), flashes++, void load())} />
    {:else if chan}
      <p class="ui-hint">For {platformLabel(chan.platform)} chat.</p>
    {/if}
    {#if total > 6}
      <label class="find">
        <span class="sr-only">Find a set</span>
        <Icon name="search" size={15} />
        <input class="ui-input" type="search" placeholder="Find a set…" bind:value={query} />
      </label>
    {/if}
  </div>

  {#if problem}
    <p class="ui-error" role="alert">{problem} <button class="ui-btn ghost small" type="button" onclick={() => load()}>Try again</button></p>
  {:else if !groups}
    <ul class="groups" aria-busy="true" aria-label="Loading sets">
      {#each [0, 1] as i (i)}<li class="group skel"><div class="ghead"></div><div class="srow"></div><div class="srow"></div></li>{/each}
    </ul>
  {:else if !total}
    <p class="ui-hint empty">There are no sets you can put on this channel yet. Create one under Emote sets first.</p>
  {:else if !shown.length}
    <p class="ui-hint empty">No set is called “{query.trim()}”.</p>
  {:else}
    <ul class="groups">
      {#each shown as g (g.account.id)}
        {@const isOpen = !!needle || !closed[g.account.id]}
        <li class="group">
          <button class="ghead" type="button" aria-expanded={isOpen} onclick={() => (closed = { ...closed, [g.account.id]: isOpen })}>
            <Icon name={isOpen ? 'chevron-down' : 'chevron-right'} size={14} />
            <Avatar src={g.account.avatar} name={clean(g.account.displayName)} size={20} tone="tool" />
            <span class="gname"><bdi>{clean(g.account.displayName)}</bdi></span>
            <span class="ui-hint ui-num">{count(g.sets.length)} {g.sets.length === 1 ? 'set' : 'sets'}</span>
          </button>
          {#if isOpen}
            <ul class="sets">
              {#each g.sets as s (s.id)}
                {@const on = s.id === activeId}
                <li class="srow" class:on>
                  <span class="sname"><bdi>{clean(s.name)}</bdi></span>
                  <span class="ui-hint meta"><span class="ui-num">{count(s.slotsUsed)} / {count(s.capacity)}</span> · {VIS[s.visibility] ?? s.visibility}</span>
                  {#if on}
                    <span class="now"><Icon name="check" size={14} />Active</span>
                  {:else}
                    <button class="ui-btn secondary small" type="button" disabled={!!busy} onclick={() => activate(s.id, s.name)}>{busy === s.id ? 'Activating…' : 'Activate'}</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#snippet footer()}<button class="ui-btn secondary" type="button" disabled={!!busy} onclick={() => dlg.close()}>Close</button>{/snippet}
</Dialog>

<style>
  :global(.swap-dialog) { width: min(640px, calc(100vw - 24px)); }
  .ttl { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .tx { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .plat { display: inline-flex; flex: none; align-items: center; gap: 5px; padding: 2px 8px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    font-size: var(--t-small); font-weight: 600; line-height: 1.4; color: var(--text); animation: plat-flash 1.4s var(--ease) both; }
  @keyframes plat-flash { 0%, 35% { background: var(--accent-wash); border-color: var(--accent-border); color: var(--accent-text); } 100% { background: transparent; } }
  @media (prefers-reduced-motion: reduce) { .plat { animation: none; } }
  .top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .top p { margin: 0; }
  .top p a { color: var(--accent-text); font-weight: 600; }
  .find { position: relative; display: flex; align-items: center; flex: 1 1 200px; max-width: 280px; color: var(--dim); }
  .find :global(svg) { position: absolute; left: 10px; pointer-events: none; }
  .find input { width: 100%; padding-left: 32px; }
  .empty { margin: 8px 0; }
  .groups, .sets { list-style: none; margin: 0; padding: 0; }
  .groups { display: grid; gap: 8px; }
  .group { border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--surface); overflow: hidden; }
  .ghead { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 40px; padding: 0 12px; border: 0; background: var(--surface-2);
    color: var(--text); font: inherit; font-weight: 600; text-align: left; cursor: pointer; }
  .ghead[aria-expanded='true'] { border-bottom: 1px solid var(--border); }
  .ghead:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .gname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .srow { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 0 12px; }
  .sets .srow + .srow { border-top: 1px solid var(--border); }
  .srow.on { background: var(--accent-dim); }
  .sname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .meta { flex: none; }
  .now { display: inline-flex; align-items: center; gap: 4px; min-width: 76px; justify-content: center; color: var(--green); font-size: var(--t-small); font-weight: 600; }
  .srow .ui-btn { min-width: 76px; }
  .skel .ghead, .skel .srow { background: var(--surface-2); }
  .skel .srow { margin: 8px 12px; min-height: 28px; border-radius: var(--radius-btn); background: var(--surface-hover); }
  @media (hover: hover) { .ghead:hover { background: var(--surface-hover); } }
  @media (max-width: 479.98px) { .meta { display: none; } }
</style>
