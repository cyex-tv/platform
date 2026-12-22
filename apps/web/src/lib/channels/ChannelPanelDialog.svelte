<script lang="ts">
  // The Schedules and Channel settings pop-ups of the Channel dashboard (owner, 2026/12/22; they
  // replace the old /me/channels page). At the top the channels you may manage (yours, then the
  // accounts you edit with the pop-up's permission, panels.ts), below it that channel's schedules
  // or settings. Compact: one picker row, then dense rows, so it needs no scrollbar of its own on a
  // laptop; on a phone the dialog itself scrolls.
  //   <ChannelPanelDialog bind:this={dlg} {data} me={id} onchanged={…} />    dlg.open('settings', 'twitch:123')
  import Dialog from '$lib/components/Dialog.svelte';
  import { clean } from '$lib/format';
  import type { MyChannelsQuery } from '$lib/gql/graphql';
  import { platformLabel } from '$lib/shell/account';
  import ChannelSchedules from './ChannelSchedules.svelte';
  import ChannelSettings from './ChannelSettings.svelte';
  import { canActivate, canEditSchedules, channelKey, eligibleChannels, pickChannel, type ChannelPanel } from './panels';

  type Props = {
    data: MyChannelsQuery | null | undefined;
    me: string | undefined;
    /** Something was saved; `activeSet` when a channel's active set changed. */
    onchanged?: (activeSet: boolean) => void;
    onclose?: () => void;
  };
  let { data, me, onchanged, onclose }: Props = $props();

  let dlg: Dialog;
  let panel = $state<ChannelPanel>('settings');
  let selected = $state<string | null>(null);
  const list = $derived(eligibleChannels(data, panel, me));
  const entry = $derived(list.find((e) => channelKey(e.channel) === selected) ?? list[0]);
  const own = $derived(list.filter((e) => e.owner === null));
  const owners = $derived([...new Set(list.filter((e) => e.owner !== null).map((e) => e.channel.account.id))]);
  const label = (e: (typeof list)[number]) => `${platformLabel(e.channel.platform)} · ${clean(e.channel.login)}`;

  /** Opens a pop-up on a channel (its key), or on an owner's first channel, or the first. */
  export function open(which: ChannelPanel, channel: string | null = null, owner: string | null = null) {
    panel = which;
    selected = pickChannel(eligibleChannels(data, which, me), channel, owner);
    dlg.open();
  }
  export function isOpen() {
    return dlg?.isOpen() ?? false;
  }
</script>

<Dialog bind:this={dlg} class="chan-panel" title={panel === 'schedules' ? 'Schedules' : 'Channel settings'} {onclose}>
  {#if entry}
    <div class="pick">
      <label for="chan-panel-pick">Channel</label>
      <select id="chan-panel-pick" class="ui-input" bind:value={selected}>
        {#if own.length}
          <optgroup label="Your channels">
            {#each own as e (channelKey(e.channel))}<option value={channelKey(e.channel)}>{label(e)}</option>{/each}
          </optgroup>
        {/if}
        {#each owners as id (id)}
          {@const theirs = list.filter((e) => e.owner !== null && e.channel.account.id === id)}
          <optgroup label="{clean(theirs[0].owner ?? '')} · editor">
            {#each theirs as e (channelKey(e.channel))}<option value={channelKey(e.channel)}>{label(e)}</option>{/each}
          </optgroup>
        {/each}
      </select>
    </div>
    {#key panel + channelKey(entry.channel)}
      {#if panel === 'settings'}
        <ChannelSettings {entry} {onchanged} />
      {:else if entry.sets.length}
        <ChannelSchedules platform={entry.channel.platform} id={entry.channel.platformChannelId} key={channelKey(entry.channel).replace(':', '-')}
          sets={entry.sets} activeSetId={entry.channel.activeSetId} canActivate={canActivate(entry.permissions)} canEdit={canEditSchedules(entry.permissions)}
          onactive={(id) => { if ((entry.channel.activeSetId ?? null) !== id) { entry.channel.activeSetId = id; onchanged?.(true); } }} />
      {:else}
        <p class="none">Schedules switch between channel sets. {entry.owner === null ? 'You have' : `${clean(entry.owner)} has`} none yet.</p>
      {/if}
    {/key}
  {:else}
    <p class="none">No channels to manage yet. Link Twitch or Kick to add yours.</p>
  {/if}
  {#snippet footer()}<button class="ui-btn secondary" type="button" onclick={() => dlg.close()}>Done</button>{/snippet}
</Dialog>

<style>
  /* Wide enough for a setting's label, hint and control on one row. */
  :global(.ui-dialog.chan-panel) { width: min(600px, calc(100vw - 24px)); }
  :global(.ui-dialog.chan-panel > .body) { gap: 10px; }
  .pick { display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 12px; padding-bottom: 10px; border-bottom: 1px solid var(--border); }
  .pick label { font-size: var(--t-small); font-weight: 600; }
  .pick select { max-width: 320px; justify-self: end; width: 100%; }
  .none { margin: 0; font-size: var(--t-small); color: var(--muted); }
  /* The schedules' rows as dense as the settings' (ChannelSettings). */
  :global(.ui-dialog.chan-panel .row) { min-height: 0; padding: 8px 0; }
  :global(.ui-dialog.chan-panel .row:last-child) { border-bottom: 0; }
</style>
