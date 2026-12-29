<script lang="ts">
  // Reports about an account's emotes, profile pictures and offline screens and the reports it filed (accountReports), newest first.
  import PanelState from './ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import { clean, dateTime } from '$lib/format';
  import type { AccountReportsQuery } from '$lib/gql/graphql';
  import Avatar from '$lib/components/Avatar.svelte';
  import { ACCOUNT_REPORTS } from '$lib/queries';
  import Thumb from '$lib/tool/Thumb.svelte';
  import AccountLink from './AccountLink.svelte';
  import Box from './ui/Box.svelte';
  import More from './ui/More.svelte';

  type Row = AccountReportsQuery['accountReports']['about'][number];
  let { accountId }: { accountId: string } = $props();

  let data = $state<AccountReportsQuery['accountReports'] | null>(null);
  let problem = $state('');
  const LIMIT = 5;
  const open = $state({ about: false, by: false });
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = '';
    try {
      const r = (await gql(ACCOUNT_REPORTS, { accountId })).accountReports;
      if (mine === seq) data = r;
    } catch (e) {
      if (mine === seq) problem = e instanceof Error ? e.message : 'Couldn’t load reports.';
    }
  }
  $effect(() => {
    void accountId;
    data = null;
    load();
  });

  const STATE = { OPEN: 'Open', DISMISSED: 'Dismissed', ACTIONED: 'Taken down' } as const;
  // A picture isn't taken down: it is removed. Nor is an emote that was rejected or deleted alone; one
  // that is back since (restored, or approved after all) is only called resolved.
  function stateOf(r: Row): string {
    if (r.state !== 'ACTIONED') return STATE[r.state];
    if (r.kind !== 'EMOTE' || !r.emote) return 'Removed';
    if (r.emote.state === 'TAKEN_DOWN') return STATE.ACTIONED;
    return r.emote.deleted ? 'Deleted' : r.emote.state === 'REJECTED' ? 'Rejected' : 'Resolved';
  }
</script>

{#snippet list(rows: Row[], who: 'owner' | 'reporter', empty: string, which: 'about' | 'by')}
  {#if rows.length}
    <ul class="ui-list">
      {#each open[which] ? rows : rows.slice(0, LIMIT) as r (r.id)}
        <li>
          {#if r.emote}<Thumb emote={r.emote} name={clean(r.emote.name)} box={36} />{:else if r.picture}<Avatar src={r.picture.picture.files.animatedUrl ?? r.picture.picture.files.staticUrl} animated={r.picture.picture.animated} name={r.picture.account?.displayName ?? ''} size={36} tone="tool" />{:else if r.offlineScreen?.posterUrl}<img class="still" src={r.offlineScreen.posterUrl} alt="" />{/if}
          <span class="what">
            <strong>
              {#if r.emote}<a href="/emotes/{encodeURIComponent(r.emote.id)}"><bdi>{clean(r.emote.name)}</bdi></a>{:else if r.kind === 'PICTURE'}Profile picture{r.picture ? '' : ' (gone)'}{:else if r.kind === 'OFFLINE_SCREEN'}Offline screen{r.offlineScreen ? '' : ' (gone)'}{:else}Deleted emote{/if}
              <span class="adm-flags"><span class:warn={r.state === 'ACTIONED'} class:on={r.state === 'OPEN'}>{stateOf(r)}</span></span>
            </strong>
            <span class="reason">“<bdi>{clean(r.reason)}</bdi>”</span>
            <span class="ui-hint ui-num">
              {dateTime(r.createdAt)}
              {#if who === 'reporter' && r.reporterId}{' · by '}<AccountLink id={r.reporterId} />{/if}
              {#if who === 'owner' && r.emote?.owner}{' · emote by '}<AccountLink id={r.emote.owner.id} name={r.emote.owner.displayName} />{/if}
              {#if who === 'owner' && r.picture?.account}{' · picture by '}<AccountLink id={r.picture.account.id} name={r.picture.account.displayName} />{/if}
              {#if r.resolution}{' · '}<bdi>{clean(r.resolution)}</bdi>{/if}
            </span>
          </span>
        </li>
      {/each}
    </ul>
    <More total={rows.length} limit={LIMIT} bind:expanded={open[which]} />
  {:else}
    <p class="box-none">{empty}</p>
  {/if}
{/snippet}

<Box title="Reports">
  {#if problem || !data}
    <PanelState problem={problem} what="reports" onretry={load} />
  {:else}
    <h3 class="box-sub">About their emotes, picture and offline screen</h3>
    {@render list(data.about, 'reporter', 'No reports against their emotes, picture or offline screen.', 'about')}
    <h3 class="box-sub">Filed by them</h3>
    {@render list(data.by, 'owner', 'No reports filed.', 'by')}
  {/if}
</Box>

<style>
  .still { flex: none; width: 64px; height: 36px; border-radius: var(--radius); object-fit: contain; background: var(--elevated); }
  .what { display: grid; gap: 1px; flex: 1; min-width: 0; }
  .what strong { display: flex; align-items: center; gap: 8px; min-width: 0; font-weight: 600; font-size: var(--t-small); }
  .what strong a { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what strong .adm-flags { flex: none; }
  .reason { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); color: var(--muted); }
  .what .ui-hint { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* a touch target of at least 24px (WCAG 2.5.8) */
  a { display: inline-flex; align-items: center; min-height: 24px; }
</style>
