<script lang="ts">
  // One account's entitlements as a table: every badge, paint and role it holds or held, how each
  // is attached (staff grant with who, when and why, a shop order, a redeem code batch, an event,
  // the User role, the owner list) and when it ended. Rows come from entitlementGraph. Staff
  // grants of badges and paints held now can be revoked here (cosmetics.grant).
  import { gql } from '$lib/api';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, dateTime, iso } from '$lib/format';
  import { ENTITLEMENT_GRAPH, REVOKE_COSMETIC } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import ReasonDialog from '$lib/tool/ReasonDialog.svelte';
  import AccountLink from './AccountLink.svelte';
  import { KIND_LABEL, how, type Grant } from './graph';
  import { stepHref } from './subscriber-rewards';
  import { lookUp } from './names.svelte';

  type Props = { accountId: string; mayRevoke?: boolean };
  let { accountId, mayRevoke = false }: Props = $props();

  const L = loader(async ({ fetch }) => {
    const r = await gql(ENTITLEMENT_GRAPH, { accountId }, fetch);
    return r.entitlementGraph as Grant[];
  });
  let show = $state<'held' | 'ever'>('held');

  const ORDER = { ROLE: 0, BADGE: 1, PAINT: 2, EVENT_SET: 3 } as const;
  const rows = $derived.by(() => {
    const all = L.data ?? [];
    const time = (g: Grant) => g.grantedAt ?? '';
    return all
      .filter((g) => show === 'ever' || g.active)
      .toSorted((a, b) => ORDER[a.kind] - ORDER[b.kind] || a.itemName.localeCompare(b.itemName) || time(b).localeCompare(time(a)));
  });
  const held = $derived((L.data ?? []).filter((g) => g.active).length);

  $effect(() => {
    lookUp((L.data ?? []).flatMap((g) => [g.grantedBy, g.revokedBy]));
  });

  const direct = (g: Grant) => g.active && g.source === 'STAFF' && g.kind !== 'ROLE' && g.kind !== 'EVENT_SET';

  let target = $state<Grant | null>(null);
  let dialog = $state<ReasonDialog>();
  async function revoke(reason: string) {
    const g = target;
    if (!g || g.kind === 'ROLE' || g.kind === 'EVENT_SET') return;
    try {
      await gql(REVOKE_COSMETIC, { accountId, kind: g.kind, cosmeticId: g.itemId, reason: reason || null });
      notify(`Revoked ${iso(g.itemName)}.`);
      await L.reload();
    } catch (err) {
      fail(err);
      throw err;
    }
  }
</script>

<LoadGate source={L} label="Loading entitlements…">
  {#snippet children(grants)}
    <div class="adm-toolbar">
      <Segmented label="Show" size="s" value={show} onchange={(v) => (show = v)}
        options={[{ value: 'held', label: `Active (${count(held)})` }, { value: 'ever', label: `All time (${count(grants?.length ?? 0)})` }]} />
    </div>
    {#if !rows.length}
      <State bare title={show === 'held' ? 'Nothing attached to this account.' : 'No entitlements yet.'}>
        {#if show === 'held' && grants?.length}Switch to All time to see what it had before.{/if}
      </State>
    {:else}
      <div class="scroll">
        <table class="adm-table">
          <thead>
            <tr>
              <th>Item</th>
              <th>Source</th>
              <th>Granted by</th>
              <th>Granted</th>
              <th>Revoked</th>
              {#if mayRevoke}<th class="shrink"><span class="sr-only">Actions</span></th>{/if}
            </tr>
          </thead>
          <tbody>
            {#each rows as g (g.kind + g.itemId + g.source + (g.grantedAt ?? '') + (g.revokedAt ?? ''))}
              <tr class:past={!g.active}>
                <td><span class="item"><bdi>{clean(g.itemName)}</bdi><span class="sub">{KIND_LABEL[g.kind]}</span></span></td>
                <td>{#if g.rewardId}<a href={stepHref(g.rewardId)}>{how(g)}</a>{:else}{how(g)}{/if}{#if g.reason}<span class="sub reason" title={g.reason}><bdi>{clean(g.reason)}</bdi></span>{/if}</td>
                <td>{#if g.grantedBy}<AccountLink id={g.grantedBy} />{:else}<span class="ui-hint">-</span>{/if}</td>
                <td class="when">{g.grantedAt ? dateTime(g.grantedAt) : '-'}</td>
                <td>{#if g.revokedAt}<span class="when">{dateTime(g.revokedAt)}</span>{#if g.revokedBy}<span class="sub">by <AccountLink id={g.revokedBy} /></span>{/if}{:else}<span class="ui-hint">Active</span>{/if}</td>
                {#if mayRevoke}<td class="shrink act">{#if direct(g)}<button class="ui-btn ghost small" type="button" onclick={() => { target = g; dialog?.open(); }}>Revoke</button>{/if}</td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="ui-hint tally adm-num">{count(rows.length)} {rows.length === 1 ? 'entitlement' : 'entitlements'}</p>
    {/if}
  {/snippet}
</LoadGate>

<ReasonDialog bind:this={dialog} title="Revoke cosmetic?" hint="If equipped, it’s removed immediately. The reason is recorded in the audit log." action="Revoke" danger optional onsubmit={revoke} />

<style>
  .scroll { overflow-x: auto; }
  .adm-table { min-width: 720px; }
  tr.past td { color: var(--muted); }
  .item { display: grid; gap: 2px; min-width: 140px; }
  .item bdi { font-weight: 600; color: var(--text); }
  tr.past .item bdi { color: var(--muted); }
  .sub { display: block; font-size: var(--t-fine); color: var(--dim); }
  .reason { max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { white-space: nowrap; font-size: var(--t-fine); }
  td:nth-child(2) { min-width: 180px; }
  .act { text-align: right; }
  .tally { margin: 8px 12px; }
</style>
