<script lang="ts">
  import { gql } from '$lib/api';
  import { SET_HISTORY, RESTORE_SET } from '$lib/queries/set-history';
  import { clean, count } from '$lib/format';
  import { loader } from './loader.svelte';
  import LoadGate from './LoadGate.svelte';
  import Confirm from './Confirm.svelte';
  import { fail, notify } from './notices.svelte';
  import { bundle } from './set-history';

  let { setId, setName, owner, onchange }: {
    setId: string; setName: string; owner: boolean; onchange: () => Promise<void>;
  } = $props();
  const history = loader(async ({ fetch }) => (await gql(SET_HISTORY, { setId }, fetch)).setHistory);
  const stamp = new Intl.DateTimeFormat(undefined, {
    month: 'short', day: 'numeric', year: 'numeric', hour: 'numeric', minute: '2-digit', timeZoneName: 'short',
  });
  const local = (at: string) => stamp.format(new Date(at));
  const exact = new Intl.DateTimeFormat(undefined, { timeStyle: 'medium', dateStyle: 'medium' });
  let selected = $state('');
  let busy = $state(false);
  async function restore(at: string, expectedVersion: string) {
    if (busy) return;
    busy = true;
    try {
      const { restoreSetSnapshot } = await gql(RESTORE_SET, { setId, at, expectedVersion });
      notify(restoreSetSnapshot ? 'Set restored.' : 'The set already matches this snapshot.');
      if (restoreSetSnapshot) await onchange();
    } catch (err) {
      fail(err);
    } finally {
      await history.reload();
      busy = false;
    }
  }
</script>

<LoadGate source={history} label="Loading activity…">
  {#snippet children(data)}
    {@const snapshot = data.snapshots.find((s) => s.at === selected) ?? data.snapshots[0]}
    <section>
      {#if owner}
        <div class="snapshot">
          <h2>Snapshots</h2>
          {#if snapshot}
            <p>Saved at midnight CET. Times below are local to you.</p>
            <div class="line">
              <select class="ui-input" aria-label="Snapshot" value={snapshot.at} disabled={busy} onchange={(e) => selected = e.currentTarget.value}>
                {#each data.snapshots as s}
                  <option value={s.at}>{local(s.at)} · {count(s.total)} {s.total === 1 ? 'emote' : 'emotes'}</option>
                {/each}
              </select>
              {#if snapshot.added || snapshot.removed}
                {#key snapshot.at + data.version}
                  <Confirm label="Restore" confirm={`Click again: Restore ${local(snapshot.at)}`} wide busy={busy || history.loading} onconfirm={() => restore(snapshot.at, data.version)} />
                {/key}
              {/if}
            </div>
            {#if snapshot.added || snapshot.removed}
              <p aria-live="polite">Adds {count(snapshot.added)} and removes {count(snapshot.removed)}. Renames count as both. Your settings and editors stay the same.</p>
            {:else if !snapshot.unavailable}
              <p>This snapshot matches the current set.</p>
            {/if}
            {#if snapshot.unavailable}<p>{count(snapshot.unavailable)} {snapshot.unavailable === 1 ? 'emote of that day stays out: it’s' : 'emotes of that day stay out: they’re'} gone or not allowed any more.</p>{/if}
          {:else}
            <p>Your first snapshot will be available at midnight CET. We keep the last seven.</p>
          {/if}
        </div>
      {/if}
      <div class="line"><h2>Recent activity</h2><button class="ui-btn secondary" disabled={busy || history.loading} onclick={() => history.reload()}>Refresh</button></div>
      <p>Last 100 actions. Similar edits by the same person are grouped for 10 minutes.</p>
      {#each bundle(data.actions) as group (group)}
        {@const first = group[0]}
        <details>
          <summary>
            <bdi>{clean(first.actorName ?? 'Former user')}</bdi> {first.action}
            {#if first.action !== 'restored'}
              {group.length} {group.length === 1 ? 'emote' : 'emotes'} {first.action === 'added' ? 'to' : first.action === 'removed' ? 'from' : 'in'}
            {/if}
            <bdi>{clean(setName)}</bdi>
            <time datetime={first.at}>{local(first.at)}</time>
          </summary>
          {#each group as item}
            <div class="entry">
              <span>{item.action === 'restored' ? 'Snapshot · ' + local(item.name) : clean(item.name)}{#if item.nextName}{item.action === 'restored' ? ', ' : ' → '}{clean(item.nextName)}{/if}</span>
              <time datetime={item.at}>{exact.format(new Date(item.at))}</time>
            </div>
          {/each}
        </details>
      {:else}
        <p>No edits yet.</p>
      {/each}
    </section>
  {/snippet}
</LoadGate>

<style>
  section { min-width: 0; overflow-wrap: anywhere; }
  h2 { margin: 0; font-size: inherit; font-weight: 600; }
  .snapshot { margin: 16px 0 24px; padding: 16px; border: 1px solid var(--border); }
  .line, .entry { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; justify-content: space-between; }
  .snapshot .line { justify-content: flex-start; }
  select { max-width: 100%; min-width: 0; width: auto; }
  p, time { color: var(--dim); font-size: var(--t-small); font-weight: 400; }
  p { margin: 6px 0 12px; }
  p:last-child { margin-bottom: 0; }
  details { border-top: 1px solid var(--border); }
  summary { cursor: pointer; padding: 12px 0; }
  summary:hover { color: var(--accent-text); }
  bdi { font-weight: 600; }
  time { display: inline-block; font-variant-numeric: tabular-nums; }
  summary time { margin-inline-start: 8px; }
  .entry { padding: 5px 0 5px 20px; }
  .entry:last-child { padding-bottom: 14px; }
</style>
