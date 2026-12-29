<script lang="ts">
  // One channel's settings in the Channel settings pop-up (moved from the old /me/channels page,
  // owner 2026/12/22): its active set, whether chatters' personal emotes show, which emote
  // modifiers show, and its webhooks (ADR 0034, folded until opened); an editor sees the parts
  // their grant changes (panels.ts accessOf).
  // Dense rows so the pop-up needs no scrollbar of its own. One save at a time per channel; a
  // failed save puts the control back to what is saved.
  import ChannelWebhooks from '$lib/account/ChannelWebhooks.svelte';
  import Row from '$lib/components/Row.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { target as setTarget } from '$lib/components/browse/target.svelte';
  import { gql } from '$lib/api';
  import { iso } from '$lib/format';
  import type { EmoteModifierMode } from '$lib/gql/graphql';
  import { UPDATE_CHANNEL } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { setsHref } from '$lib/profile/rows';
  import { accessOf, channelKey, type Eligible } from './panels';

  type Props = {
    entry: Eligible;
    /** A saved change, so the page around can catch up (the dashboard's set rows). */
    onchanged?: (activeSetChanged: boolean) => void;
  };
  let { entry, onchanged }: Props = $props();

  type Saved = { activeSetId?: string | null; allowPersonalEmotes?: boolean; modifiers?: EmoteModifierMode };
  // What this pop-up saved or is saving, over the channel as the page loaded it (which may be a
  // plain object), so the controls always show the latest; saves are written back to the page's too.
  let local = $state<Saved>({});
  const ch = $derived({ ...entry.channel, ...local });
  const key = $derived(channelKey(ch).replace(':', '-'));
  const yours = $derived(entry.owner === null);
  // An editor sees what their grant changes: the active set (Sets or Channel settings), the rest (Channel settings).
  const access = $derived(accessOf(entry.permissions));
  let busy = $state(false);

  // Emote modifiers (`KEKW+w`): which ones the chat shows.
  const MODIFIER_OPTIONS: { value: EmoteModifierMode; label: string }[] = [
    { value: 'ALL', label: 'All' },
    { value: 'STILL', label: 'Still only' },
    { value: 'OFF', label: 'Off' },
  ];

  async function update(input: { activeSetId?: string; allowPersonalEmotes?: boolean; modifiers?: EmoteModifierMode }, revert: () => void) {
    if (busy) return revert();
    busy = true;
    try {
      const r = await gql(UPDATE_CHANNEL, { platform: ch.platform, id: ch.platformChannelId, input });
      const saved = { activeSetId: r.updateChannelSettings.activeSetId, allowPersonalEmotes: r.updateChannelSettings.allowPersonalEmotes, modifiers: r.updateChannelSettings.modifiers };
      local = saved;
      Object.assign(entry.channel, saved);
      if (setTarget.sets) void setTarget.refresh();
      onchanged?.(input.activeSetId !== undefined);
      notify('Saved. Chat updates within seconds.');
    } catch (err) {
      revert();
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="cs">
  {#if access.pick}
    <Row label="Active set" for="cs-set-{key}" hint={ch.separateSets ? 'This platform only.' : 'All linked platforms.'}>
      <select id="cs-set-{key}" class="ui-input pick" aria-disabled={busy} value={ch.activeSetId ?? ''}
        onchange={(e) => { const el = e.currentTarget; update({ activeSetId: el.value }, () => (el.value = ch.activeSetId ?? '')); }}>
        <option value="">None</option>
        {#each entry.sets as s (s.id)}<option value={s.id}>{iso(s.name)}</option>{/each}
        <!-- The active set may not be one of the options (an owner's personal set): keep it selected. -->
        {#if ch.activeSetId && !entry.sets.some((o) => o.id === ch.activeSetId)}<option value={ch.activeSetId} disabled>Another set</option>{/if}
      </select>
    </Row>
    {#if entry.sets.length === 0}
      <p class="none">{yours ? 'You have' : `${iso(entry.owner ?? '')} has`} no channel sets yet. <a href={setsHref(ch.account.id)}>Create one</a></p>
    {/if}
  {/if}
  {#if access.settings}
  <Row label="Personal emotes" for="cs-pe-{key}" inline hint="Chatters’ personal sets show in chat.">
    <input id="cs-pe-{key}" class="ui-switch" type="checkbox" aria-disabled={busy} checked={ch.allowPersonalEmotes}
      onchange={(e) => { const el = e.currentTarget; update({ allowPersonalEmotes: el.checked }, () => (el.checked = ch.allowPersonalEmotes)); }} />
  </Row>
  <Row label="Emote modifiers" hint={modifiersHint}>
    <Segmented label="Emote modifiers in {yours ? 'your' : 'this'} chat" size="s" options={MODIFIER_OPTIONS} value={ch.modifiers}
      onchange={(v) => { const before = ch.modifiers; local = { ...local, modifiers: v }; update({ modifiers: v }, () => (local = { ...local, modifiers: before })); }} />
  </Row>
  <ChannelWebhooks platform={ch.platform} id={ch.platformChannelId} {key} />
  {/if}
</div>

{#snippet modifiersHint()}
  <span class="mh">Effects like <code>KEKW+w</code>. <a href="/help/emote-modifiers">How they work</a></span>
{/snippet}

<style>
  /* Busy keeps focus (a disabled control would drop it): dim it instead. */
  [aria-disabled='true'] { opacity: .55; cursor: progress; }
  .cs { min-width: 0; }
  /* Dense rows: the pop-up should fit 1280×800 without a scrollbar of its own. */
  .cs :global(.row) { min-height: 0; padding: 8px 0; }
  .pick { width: auto; min-width: 0; max-width: min(100%, 240px); text-overflow: ellipsis; }
  .none { margin: 0; padding: 6px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); color: var(--muted); }
  .none a, .mh a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .mh code { font-family: var(--font-mono); font-size: .95em; }
</style>
