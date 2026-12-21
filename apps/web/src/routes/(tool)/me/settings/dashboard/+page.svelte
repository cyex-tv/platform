<script lang="ts">
  import { gql } from '$lib/api';
  import { MY_CHANNELS, CHANNEL_ACTIVATABLE_SETS, UPDATE_CHANNEL } from '$lib/queries';
  import type { MyChannelsQuery, ChannelActivatableSetsQuery } from '$lib/gql/graphql';
  import { loader } from '$lib/tool/loader.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { forgetProfile } from '$lib/profile/data.svelte';
  import { target } from '$lib/components/browse/target.svelte';
  import { clean, count } from '$lib/format';
  import { platformLabel } from '$lib/shell/account';
  import Section from '$lib/components/Section.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import EmoteUsage from '$lib/channels/EmoteUsage.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';

  type Channel = MyChannelsQuery['myChannels'][number];
  type Group = ChannelActivatableSetsQuery['channelActivatableSets'][number];
  const L = loader(async ({ fetch }) => {
    const { myChannels, mySets } = await gql(MY_CHANNELS, {}, fetch);
    const first = myChannels[0];
    const groups: Group[] = first ? (await gql(CHANNEL_ACTIVATABLE_SETS, {
      platform: first.platform, id: first.platformChannelId,
    }, fetch)).channelActivatableSets : [];
    return { channels: myChannels, groups, mine: new Set(mySets.map((s) => s.id)) };
  });
  const channels = $derived(L.data?.channels ?? []);
  const groups = $derived(L.data?.groups ?? []);
  const sets = $derived(groups.flatMap((g) => g.sets));
  const separate = $derived(channels[0]?.separateSets ?? false);
  const different = $derived(new Set(channels.map((c) => c.activeSetId)).size > 1);
  let platform = $state('');
  const current = $derived(channels.find((c) => c.platform === platform) ?? channels[0]);
  let saving = $state(false);
  let joining = $state(false);
  let choice = $state('');
  const label = (c: Channel) => platformLabel(c.platform) + ' · ' + clean(c.login);
  const name = (id?: string | null) => id ? clean(sets.find((s) => s.id === id)?.name ?? 'Current set') : 'None';

  async function update(c: Channel, input: { separateSets?: boolean; activeSetId?: string }) {
    if (saving) return;
    saving = true;
    try {
      await gql(UPDATE_CHANNEL, { platform: c.platform, id: c.platformChannelId, input });
      joining = false;
      forgetProfile();
      await L.reload();
      void target.refresh();
      notify(input.separateSets === true ? 'You can now change each platform separately.' :
        input.separateSets === false ? 'All platforms now share one set.' : 'Active set updated.');
    } catch (e) {
      fail(e);
    } finally {
      saving = false;
    }
  }
  function mode(value: string) {
    if (saving || !current) return;
    if (value === 'separate') {
      joining = false;
      if (!separate) void update(current, { separateSets: true });
    } else if (separate) {
      joining = true;
      choice = current.activeSetId ?? '';
    }
  }
</script>

<svelte:head><title>Channel dashboard - cyex.tv</title></svelte:head>

{#snippet options()}
  <option value="">None</option>
  {#each groups as g (g.account.id)}
    <optgroup label={clean(g.account.displayName)}>
      {#each g.sets as s (s.id)}<option value={s.id}>{clean(s.name)} · {count(s.slotsUsed)}/{count(s.capacity)}</option>{/each}
    </optgroup>
  {/each}
{/snippet}

{#snippet picker(c: Channel, shared: boolean)}
  {@const active = sets.find((s) => s.id === c.activeSetId)}
  <div class="picker">
    <div class="identity">
      <Icon name={shared ? 'link' : c.platform === 'TWITCH' ? 'twitch' : 'kick'} size={17} />
      <strong>{shared ? 'All platforms' : label(c)}</strong>
    </div>
    <select class="ui-input" aria-label={shared ? 'Active set on all platforms' : 'Active set for ' + label(c)}
      value={c.activeSetId ?? ''} disabled={saving || L.loading || joining}
      onchange={(event) => {
        const id = event.currentTarget.value;
        event.currentTarget.value = c.activeSetId ?? '';
        void update(c, { activeSetId: id });
      }}>
      {#if c.activeSetId && !active}<option value={c.activeSetId} disabled>Current set</option>{/if}
      {@render options()}
    </select>
    {#if active}
      <a class="ui-btn secondary set-action" href={L.data?.mine.has(active.id) ? '/me/sets/' + active.id : '/sets/' + active.id}>{L.data?.mine.has(active.id) ? 'Edit set' : 'View set'}</a>
      <div class="meter">
        <span><i style:width="{Math.min(100,100*active.slotsUsed/active.capacity)}%"></i></span>
        <small>{count(Math.max(0,active.capacity-active.slotsUsed))} free</small>
      </div>
    {/if}
  </div>
{/snippet}

<div class="dashboard">
<PageHead title="Channel dashboard" />
<LoadGate source={L} label="Loading channels…">
  {#snippet children()}
    {#if current}
      <Section title="Active sets">
        {#snippet actions()}<a class="ui-btn secondary set-action" href="/me/sets">Manage sets</a>{/snippet}
        {#if channels.length > 1}
          <Segmented label="Set sharing" value={joining || !separate ? 'shared' : 'separate'}
            options={[{ value:'shared', label:'One set for all', disabled:saving },{ value:'separate', label:'Per platform', disabled:saving }]}
            onchange={mode} />
          {#if joining}
            <div class="join">
              <label for="shared-set">Which set should Twitch and Kick use?</label>
              <select id="shared-set" class="ui-input" bind:value={choice} disabled={saving}>{@render options()}</select>
              <p class="ui-hint">Both channels switch immediately. Your other sets stay in your library.</p>
              <div class="actions">
                <button class="ui-btn secondary" disabled={saving} onclick={() => joining = false}>Cancel</button>
                <button class="ui-btn primary" disabled={saving || (!!choice && !sets.some((s) => s.id === choice))}
                  onclick={() => update(current!, { separateSets:false, activeSetId:choice })}>Use {name(choice)} on both</button>
              </div>
            </div>
          {:else}
            <p class="ui-hint">{separate ? 'Changing a set only affects that platform.' : 'A manual change updates both channels. Schedules still run on each platform separately.'}</p>
          {/if}
        {/if}
        {#if separate || different || channels.length === 1}
          {#each channels as c (c.platform)}{@render picker(c, false)}{/each}
        {:else}
          {@render picker(current, true)}
        {/if}
        {#if !sets.length}<a href="/me/sets">Create a channel set</a>{/if}
        <div class="links">
          <a href="/search">Browse emotes</a>
          <a href="/me/channels">Schedules and channel settings</a>
          {#if channels.length === 1}<a href="/me/settings/account">Link another platform</a>{/if}
        </div>
      </Section>
      {#if channels.length > 1}
        <div class="switch">
          <Segmented label="Usage by platform" value={current.platform}
            options={channels.map((c) => ({ value:c.platform, label:platformLabel(c.platform) }))}
            onchange={(p) => platform = p} />
        </div>
      {/if}
      {#key current.platform + current.platformChannelId}
        <EmoteUsage channel={current.platform.toLowerCase() + ':' + current.platformChannelId} label={label(current)} />
      {/key}
    {:else}
      <Section title="Connect a channel" lead="Link Twitch or Kick to choose a set and see emote usage.">
        <a class="ui-btn secondary" href="/me/settings/account">Open connections</a>
      </Section>
    {/if}
  {/snippet}
</LoadGate>
</div>

<style>
  .dashboard { container-type:inline-size; }
  .dashboard :global(.sec) { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card);
    padding: 14px 16px; margin-bottom: 16px; }
  .dashboard .switch, .dashboard :global(h1) { background: var(--bg); }
  .dashboard :global(.sec .ui-input) { background: var(--bg); }
  .picker, .identity, .links, .meter, .actions { display:flex; align-items:center; gap:10px; }
  .picker,.links,.actions { flex-wrap:wrap; }
  .picker { padding:16px 0; border-top:1px solid var(--border); }
  .dashboard .set-action { width:8.5rem; height:var(--ctl-h); padding-inline:8px; }
  .dashboard :global(.sec-head) { flex-wrap:wrap; }
  .picker { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,2fr) auto; }
  .picker select { grid-column:2 / -1; width:100%; }
  .picker:has(.set-action) select { grid-column:2; }
  .meter { grid-column:1/-1; }
  @container (max-width:620px) {
    .picker { grid-template-columns:minmax(0,1fr) auto; }
    .identity { grid-column:1/-1; }
    .picker select { grid-column:1/-1; }
    .picker:has(.set-action) select { grid-column:1; }
  }
  @container (max-width:390px) {
    .picker { grid-template-columns:minmax(0,1fr); }
    .picker .set-action { justify-self:end; }
  }
  .identity { min-width:0; }
  .identity strong { overflow-wrap:anywhere; }
  .identity :global(svg) { flex:none; }
  .picker select { min-width:0; max-width:100%; }
  .meter { width:100%; color:var(--dim); font-variant-numeric:tabular-nums; }
  .meter span { height:4px; flex:1; background:var(--border); }
  .meter i { display:block; height:100%; background:var(--muted); }
  .links { gap:10px 20px; font-size:var(--t-small); padding:10px 0; }
  .switch { margin-top:24px; border-top:1px solid var(--border); padding:16px 0; }
  .join { margin:12px 0; padding:14px; border:1px solid var(--border); }
  .join select { display:block; width:100%; margin-top:10px; }
  .actions { justify-content:flex-end; }
</style>
