<script lang="ts">
  // The picture files staff removed, which can't be uploaded again (ADR 0054), on the Moderation
  // tab under the account's profile picture: the start of each file's hash (the whole hash on
  // hover), when it was blocked and by whom, and Lift. Needs avatars.remove; without it the box
  // isn't shown. Only hashes are kept, never who uploaded the file. With `kind="screens"` the same for
  // offline screens (ADR 0093, offline_screens.remove).
  import { gql } from '$lib/api';
  import type { BlockedPicturesQuery } from '$lib/gql/graphql';
  import { count, dateTime } from '$lib/format';
  import { BLOCKED_OFFLINE_SCREENS, BLOCKED_PICTURES, LIFT_OFFLINE_SCREEN_BLOCK, LIFT_PICTURE_BLOCK } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import AccountLink from './AccountLink.svelte';
  import Box from './ui/Box.svelte';
  import More from './ui/More.svelte';
  import PanelState from './ui/PanelState.svelte';

  let { kind = 'pictures' }: { kind?: 'pictures' | 'screens' } = $props();
  const screens = $derived(kind === 'screens');
  const what = $derived(screens ? 'offline screens' : 'pictures');

  type Row = BlockedPicturesQuery['blockedPictures']['items'][number];
  let data = $state<BlockedPicturesQuery['blockedPictures'] | null>(null);
  let problem = $state(false);
  let busy = $state<string | null>(null);
  const LIMIT = 5;
  let all = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = screens ? (await gql(BLOCKED_OFFLINE_SCREENS, {})).blockedOfflineScreens : (await gql(BLOCKED_PICTURES, {})).blockedPictures;
      if (mine === seq) data = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    load();
  });

  async function lift(r: Row) {
    if (busy) return;
    busy = r.sha256;
    try {
      if (screens) await gql(LIFT_OFFLINE_SCREEN_BLOCK, { sha256: r.sha256 });
      else await gql(LIFT_PICTURE_BLOCK, { sha256: r.sha256 });
      notify('Block lifted. That file can be uploaded again.');
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
      await load();
    }
  }
</script>

<Box title="Removed {what}" count={data ? count(data.total) : null}>
  {#if problem || !data}
    <PanelState {problem} what="removed {what}" onretry={load} />
  {:else if data.items.length === 0}
    <p class="box-none">No blocked {what}.</p>
  {:else}
    <table class="adm-table stack">
      <thead><tr><th>File</th><th>Removed</th><th>By</th><th><span class="sr-only">Actions</span></th></tr></thead>
      <tbody>
        {#each all ? data.items : data.items.slice(0, LIMIT) as r (r.sha256)}
          <tr>
            <td class="pk lead mono" title={r.sha256}>{r.sha256.slice(0, 12)}</td>
            <td data-l="Removed" class="mono">{dateTime(r.createdAt)}</td>
            <td data-l="By">{#if r.createdBy}<AccountLink id={r.createdBy.id} name={r.createdBy.displayName} />{:else}Unknown{/if}</td>
            <td class="act"><Confirm small tone="plain" label="Lift block" name={r.sha256.slice(0, 12)} confirm="Click again to lift" busy={busy === r.sha256} onconfirm={() => lift(r)} /></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <More total={data.items.length} limit={LIMIT} bind:expanded={all} />
    {#if data.total > data.items.length}<p class="box-none">Showing the newest {count(data.items.length)} of {count(data.total)}.</p>{/if}
  {/if}
</Box>

<style>
  .adm-table { border-top: 0; }
  .act { text-align: right; width: 1%; white-space: nowrap; }
</style>
