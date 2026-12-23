<script lang="ts">
  // An account's offline screen on its staff page (ADR 0093), in the Moderation tab beside the profile
  // picture: the screen it has set (a click plays it) and whether it shows now, Remove, and the stop on
  // uploading with who placed it, when, why, and Lift.
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import { date, dateTime } from '$lib/format';
  import type { AdminOfflineScreenFieldsFragment } from '$lib/gql/graphql';
  import { factsLine } from '$lib/offline-screens/check';
  import { ACCOUNT_OFFLINE_SCREEN, LIFT_OFFLINE_SCREEN_RESTRICTION } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import AccountLink from './AccountLink.svelte';
  import OfflineScreenActions from './OfflineScreenActions.svelte';
  import OfflineScreenPlay from './OfflineScreenPlay.svelte';
  import Box from './ui/Box.svelte';
  import PanelState from './ui/PanelState.svelte';

  type Props = { accountId: string; name: string; self?: boolean };
  let { accountId, name, self = false }: Props = $props();

  const mayRemove = can('offline_screens.remove');
  const mayRestrict = can('offline_screens.restrict');

  let info = $state<AdminOfflineScreenFieldsFragment | null>(null);
  let problem = $state(false);
  let busy = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_OFFLINE_SCREEN, { accountId })).accountOfflineScreen;
      if (mine === seq) info = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    info = null;
    load();
  });

  const current = $derived(info?.current ?? null);
  const restriction = $derived(info?.restriction ?? null);
  let actions = $state<ReturnType<typeof OfflineScreenActions>>();
  let play = $state<ReturnType<typeof OfflineScreenPlay>>();
  const target = $derived({ accountId, name, id: current?.id ?? null });

  async function lift() {
    if (busy) return;
    busy = true;
    try {
      info = (await gql(LIFT_OFFLINE_SCREEN_RESTRICTION, { accountId })).liftOfflineScreenRestriction;
      notify('Offline screen uploads allowed again.');
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<Box title="Offline screen">
  {#if problem || !info}
    <PanelState {problem} what="offline screen" onretry={load} />
  {:else}
    <div class="adm-lv pic">
      {#if current}
        <button class="thumb" type="button" data-theme="dark" aria-label="Play their offline screen" title="Play" onclick={() => play?.open(current, name)}>
          {#if current.posterUrl}<img src={current.posterUrl} alt="" decoding="async" />{/if}
          {#if current.animated}<span class="go"><Icon name="play" size={14} /></span>{/if}
        </button>
      {:else}
        <span class="thumb none" aria-hidden="true"><Icon name="tv" size={18} /></span>
      {/if}
      <span class="l">
        <strong>{current ? 'Offline screen set' : 'No offline screen'}</strong>
        <small>
          {#if current}
            {factsLine(current)} · uploaded {date(current.createdAt)}{current.flashing ? ' · flashes' : ''} · {info.shown ? 'Shows now' : 'Not shown now'}
          {:else}
            Viewers see the usual offline page
          {/if}
          {#if info.screens > 0}{' · '}{info.screens} kept{/if}
        </small>
      </span>
      <div class="v end">
        {#if mayRemove && current && !self}
          <button class="ui-btn danger small" type="button" disabled={busy} onclick={() => actions?.remove(target)}>Remove screen</button>
        {/if}
      </div>
    </div>

    <div class="adm-lv hold">
      <span class="l">
        <strong>Block offline screen uploads</strong>
        <small class:hot={!!restriction}>
          {#if restriction}
            Can’t upload offline screens {#if restriction.until}until <span class="ui-num">{dateTime(restriction.until)}</span>{:else}permanently{/if}
          {:else}
            Prevent uploading offline screens.
          {/if}
        </small>
      </span>
      <div class="v end">
        <input class="ui-switch" type="checkbox" role="switch" aria-label="Block offline screen uploads" checked={!!restriction} disabled={!mayRestrict || self || busy}
          onchange={(e) => { e.currentTarget.checked = !!restriction; if (restriction) lift(); else actions?.stop(target); }} />
      </div>
    </div>
    {#if restriction}
      <p class="why" data-testid="offline-restriction">
        <span class="reason">{restriction.reason}</span>
        <span class="ui-hint">Placed <span class="ui-num">{dateTime(restriction.createdAt)}</span>{#if restriction.createdBy}{' by '}<AccountLink id={restriction.createdBy.id} name={restriction.createdBy.displayName} />{/if}</span>
      </p>
    {/if}
    {#if self}<p class="box-none">You can’t act on your own offline screen here.</p>{/if}
    {#if !mayRemove && !mayRestrict}<p class="box-none">Needs Remove offline screens or Restrict offline screens to change.</p>{/if}
  {/if}
</Box>

<OfflineScreenActions bind:this={actions} ondone={load} />
<OfflineScreenPlay bind:this={play} />

<style>
  .adm-lv.pic { grid-template-columns: 96px minmax(0, 1fr) auto; }
  .adm-lv.hold { grid-template-columns: minmax(0, 1fr) auto; }
  .thumb { position: relative; display: grid; place-items: center; width: 96px; height: 54px; padding: 0; border: 1px solid var(--border-strong); border-radius: var(--radius); overflow: hidden;
    background: var(--bg); color: var(--text); cursor: pointer; }
  .thumb.none { border-style: dashed; background: none; color: var(--dim); cursor: default; }
  .thumb img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .thumb .go { position: relative; display: grid; place-items: center; width: 28px; height: 28px; border-radius: var(--radius); background: var(--elevated); }
  .thumb:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .l strong { font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .l small.hot { color: var(--text); font-weight: 600; }
  .v.end { justify-content: flex-end; flex-wrap: nowrap; }
  .why { display: grid; gap: 2px; margin: 0; padding: 0 0 8px; }
  .reason { overflow-wrap: anywhere; font-size: var(--t-small); color: var(--muted); }
  @media (max-width: 479.98px) { .adm-lv.pic { grid-template-columns: 96px minmax(0, 1fr); } .adm-lv.pic .v { grid-column: 1 / -1; justify-content: flex-start; } }
</style>
