<script lang="ts">
  // The Channel dashboard: the Active sets card (a row per platform: its icon, the set select and
  // Edit set, the capacity bar under the select with "x slots open" under the button; then Add
  // platform; then Schedules and Channel settings), then emote usage. Owner rules, 2026/12/22: no
  // platform name beside the icon (it is the icon's label and tooltip), controls at the tool
  // height (--ctl-h, as Start counting below), the same 12px above and below every hairline, and
  // Schedules and Channel settings as two separate buttons opening pop-ups here (they replace the
  // old /me/channels page; `?panel=settings|schedules&channel=twitch:<id>` opens one).
  import { untrack } from 'svelte';
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import { gql, linkUrl } from '$lib/api';
  import { MY_CHANNELS, CHANNEL_ACTIVATABLE_SETS, UPDATE_CHANNEL } from '$lib/queries';
  import type { MyChannelsQuery, ChannelActivatableSetsQuery } from '$lib/gql/graphql';
  import { loader } from '$lib/tool/loader.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { forgetProfile } from '$lib/profile/data.svelte';
  // Aliased: a test build rewrites a bare `target` import inside Svelte's `new.target` check.
  import { target as setTarget } from '$lib/components/browse/target.svelte';
  import { clean, count } from '$lib/format';
  import { platformLabel } from '$lib/shell/account';
  import { signInPlatforms } from '$lib/shell/signin-platforms.svelte';
  import Section from '$lib/components/Section.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import EmoteUsage from '$lib/channels/EmoteUsage.svelte';
  import ChannelPanelDialog from '$lib/channels/ChannelPanelDialog.svelte';
  import { slotsOpen, unlinkedPlatforms } from '$lib/channels/dashboard';
  import { DASHBOARD, eligibleChannels, panelFromUrl, type ChannelPanel } from '$lib/channels/panels';
  import PageHead from '$lib/tool/PageHead.svelte';

  type Channel = MyChannelsQuery['myChannels'][number];
  type Group = ChannelActivatableSetsQuery['channelActivatableSets'][number];
  const L = loader(async ({ fetch }) => {
    const all = await gql(MY_CHANNELS, {}, fetch);
    const first = all.myChannels[0];
    const groups: Group[] = first ? (await gql(CHANNEL_ACTIVATABLE_SETS, {
      platform: first.platform, id: first.platformChannelId,
    }, fetch)).channelActivatableSets : [];
    return { all, groups, mine: new Set(all.mySets.map((s) => s.id)) };
  });
  // One path to the channels (L.data.all), so a change the pop-ups make shows in the rows at once.
  const channels = $derived(L.data?.all.myChannels ?? []);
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

  // Add platform: what isn't linked yet, Twitch, Kick, Discord (Discord once the server has it).
  $effect(() => signInPlatforms.load());
  const addable = $derived(unlinkedPlatforms(session.me?.identities ?? [], signInPlatforms.discord));
  let adding = $state(false);

  // The pop-ups, and whether each has a channel to show (yours, or one you edit with its permission).
  let panels = $state<ChannelPanelDialog>();
  const can = $derived({
    schedules: eligibleChannels(L.data?.all, 'schedules', session.me?.id).length > 0,
    settings: eligibleChannels(L.data?.all, 'settings', session.me?.id).length > 0,
  });
  let changed = false;
  function closedPanel() {
    if (!changed) return;
    changed = false;
    forgetProfile();
    void L.reload();
    void setTarget.refresh();
  }
  // `?panel=` opens a pop-up once the channels are in, then leaves the address (a reload doesn't reopen it).
  let handled = '';
  $effect(() => {
    const search = page.url.search;
    const want = panelFromUrl(page.url.searchParams);
    if (!want || !L.data || !panels || search === handled) return;
    untrack(() => {
      handled = search;
      panels!.open(want.panel, want.channel, want.owner);
      const url = new URL(page.url);
      for (const k of ['panel', 'channel', 'owner']) url.searchParams.delete(k);
      replaceState(url, page.state);
    });
  });
  const openPanel = (p: ChannelPanel) => panels?.open(p);

  async function update(c: Channel, input: { separateSets?: boolean; activeSetId?: string }) {
    if (saving) return;
    saving = true;
    try {
      await gql(UPDATE_CHANNEL, { platform: c.platform, id: c.platformChannelId, input });
      joining = false;
      forgetProfile();
      await L.reload();
      void setTarget.refresh();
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
  {@const who = shared ? 'All platforms' : `${platformLabel(c.platform)}, ${clean(c.login)}`}
  <div class="picker" class:has-set={!!active}>
    <!-- The platform is the icon alone (owner, 2026/12/22); its name is the label and the tooltip. -->
    <span class="plat" role="img" aria-label={who} title={shared ? who : label(c)}>
      <Icon name={shared ? 'link' : c.platform === 'TWITCH' ? 'twitch' : 'kick'} size={17} />
    </span>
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
      <span class="bar" aria-hidden="true"><i style:width="{Math.min(100, 100 * active.slotsUsed / active.capacity)}%"></i></span>
      <small class="open">{slotsOpen(active.capacity, active.slotsUsed)}</small>
    {/if}
  </div>
{/snippet}

{#snippet addPlatform()}
  {#if addable.length === 1}
    <a class="add" href={linkUrl(addable[0].slug, DASHBOARD)}><span class="add-ico"><Icon name="plus" size={15} /></span>Add {addable[0].name}</a>
  {:else if addable.length > 1}
    <Popover label="Add platform" kind="menu" width="200px" sheet bind:open={adding}>
      {#snippet trigger(props)}
        <button class="add" type="button" {...props}><span class="add-ico"><Icon name="plus" size={15} /></span>Add platform</button>
      {/snippet}
      <div class="menu">
        {#each addable as p (p.id)}
          <a class="item" role="menuitem" tabindex="-1" href={linkUrl(p.slug, DASHBOARD)}><Icon name={p.slug} size={15} />{p.name}</a>
        {/each}
      </div>
    </Popover>
  {/if}
{/snippet}

{#snippet tools()}
  <!-- Two separate actions in the card's footer (owner, 2026/12/22): each acts on a channel, not
       on the set rows above, so they sit apart under a hairline; the header keeps Manage sets alone. -->
  {#if can.schedules || can.settings}
    <div class="tools">
      {#if can.schedules}<button class="ui-btn secondary" type="button" onclick={() => openPanel('schedules')}><Icon name="calendar" />Schedules</button>{/if}
      {#if can.settings}<button class="ui-btn secondary" type="button" onclick={() => openPanel('settings')}><Icon name="sliders" />Channel settings</button>{/if}
    </div>
  {/if}
{/snippet}

<div class="dashboard">
<PageHead title="Channel dashboard" />
<LoadGate source={L} label="Loading channels…">
  {#snippet children()}
    {#if current}
      <Section title="Active sets">
        {#snippet actions()}<a class="ui-btn secondary set-action" href="/me/sets">Manage sets</a>{/snippet}
        {#if channels.length > 1}
          <div class="sharing">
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
          </div>
        {/if}
        {#if separate || different || channels.length === 1}
          {#each channels as c (c.platform)}{@render picker(c, false)}{/each}
        {:else}
          {@render picker(current, true)}
        {/if}
        {#if !sets.length}<p class="ui-hint create"><a href="/me/sets">Create a channel set</a></p>{/if}
        {@render addPlatform()}
        {@render tools()}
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
        {@render tools()}
      </Section>
    {/if}
  {/snippet}
</LoadGate>
<ChannelPanelDialog bind:this={panels} data={L.data?.all} me={session.me?.id} onchanged={() => (changed = true)} onclose={closedPanel} />
</div>

<style>
  .dashboard { container-type:inline-size; }
  /* The card's rhythm is 12px: its padding, and the gap above and below every hairline in it. */
  .dashboard :global(.sec) { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card);
    padding: 12px 16px; margin-bottom: 16px; }
  .dashboard :global(.sec .sec-body) { margin-top: 12px; }
  .dashboard .switch, .dashboard :global(h1) { background: var(--bg); }
  .dashboard :global(.sec .ui-input) { background: var(--bg); }
  .dashboard :global(.sec-head) { flex-wrap:wrap; }
  /* The tool height for the select and every button in the card (owner, 2026/12/22). */
  .picker select.ui-input, .dashboard .set-action { height: var(--ctl-h); min-height: 0; }
  .dashboard .set-action { width:8.5rem; padding-inline:8px; }

  .sharing { padding-bottom: 12px; }
  .sharing .ui-hint { margin: 8px 0 0; }
  /* A platform row: icon | select | button; under them the bar spans the select exactly and
     "x slots open" sits in the button's column, right-aligned under it. */
  .picker { display:grid; grid-template-columns:20px minmax(0,1fr) auto; align-items:center; column-gap:10px; row-gap:8px;
    padding:12px 0; border-top:1px solid var(--border); }
  .picker select { grid-column:2 / -1; min-width:0; max-width:100%; width:100%; }
  .picker.has-set select { grid-column:2; }
  .plat { display:inline-flex; justify-content:center; color:var(--muted); }
  .plat :global(svg) { flex:none; }
  .bar { grid-column:2; height:4px; background:var(--border); }
  .bar i { display:block; height:100%; background:var(--muted); }
  .open { grid-column:3; justify-self:end; color:var(--dim); font-size:var(--t-fine); font-variant-numeric:tabular-nums; white-space:nowrap; }
  @container (max-width:390px) {
    .dashboard .set-action { width:auto; }
    .picker .open { grid-column:2 / -1; }
    .picker .bar { grid-column:2 / -1; }
  }

  /* Add platform: a quiet row under the platform rows, its plus in the icons' column. */
  .add { display:inline-flex; align-items:center; gap:10px; height:var(--ctl-s); padding:0 8px 0 0; border:0; background:none;
    font:inherit; font-size:var(--t-small); font-weight:500; color:var(--muted); text-decoration:none; cursor:pointer;
    transition:color var(--fast); }
  .add-ico { display:inline-grid; place-items:center; width:20px; height:20px; border:1px dashed var(--border-strong); border-radius:var(--radius-btn); }
  .add:active { opacity:.6; transition:none; }
  .add:focus-visible { outline:2px solid var(--focus-ring); outline-offset:2px; border-radius:var(--radius-btn); }
  @media (hover: hover) { .add:hover { color:var(--text); } .add:hover .add-ico { border-color:var(--muted); } }
  :global(html[data-input='touch']) .add { min-height:44px; }
  .menu { display:grid; gap:1px; }
  .item { display:flex; align-items:center; gap:8px; min-height:var(--menu-row); padding:0 var(--menu-row-pad); border-radius:var(--radius);
    color:var(--text); font-size:var(--menu-text); font-weight:500; text-decoration:none; transition:background-color var(--fast); }
  .item:focus-visible { outline-offset:-2px; }
  .item:active { opacity:.6; transition:none; }
  :global(html[data-input='touch']) .item { min-height:var(--menu-row-touch); }
  @media (hover: hover) { .item:hover { background:var(--row-hover); } }

  .tools { display:flex; flex-wrap:wrap; gap:8px; margin-top:12px; padding-top:12px; border-top:1px solid var(--border); }
  .create { margin:0; padding:8px 0; }
  .switch { margin-top:24px; border-top:1px solid var(--border); padding:16px 0; }
  .join { margin:12px 0 0; padding:14px; border:1px solid var(--border); }
  .join select { display:block; width:100%; margin-top:10px; }
  .actions { display:flex; flex-wrap:wrap; gap:10px; justify-content:flex-end; }
</style>
