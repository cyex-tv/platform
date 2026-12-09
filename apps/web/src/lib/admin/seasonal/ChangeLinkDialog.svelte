<script lang="ts">
  // Change a link's season or original. Either change sends the link back to review: every
  // approval it had is gone and the score is worked out again against the new family.
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import EmotePicker, { type PickedEmote } from '$lib/components/EmotePicker.svelte';
  import { clean } from '$lib/format';
  import type { SeasonFieldsFragment } from '$lib/gql/graphql';
  import { UPDATE_SEASONAL_LINK } from '$lib/queries';
  import { seasonalMessage, type Link } from './links';

  type Props = { seasons: SeasonFieldsFragment[]; onsaved: (l: Link) => void };
  let { seasons, onsaved }: Props = $props();

  let dialog: Dialog;
  let link = $state<Link | null>(null);
  let season = $state('');
  let original = $state<PickedEmote | null>(null);
  let busy = $state(false);
  let problem = $state<string | null>(null);
  const changed = $derived(!!link && (season !== link.season.key || !!original));
  // Retired seasons take no new links: only the link's own (if retired) stays listed.
  const options = $derived(seasons.filter((s) => !s.retired || s.key === link?.season.key));

  export function open(l: Link) {
    link = l;
    season = l.season.key;
    original = null;
    problem = null;
    dialog.open();
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const l = link;
    if (!l || busy || !changed) return;
    busy = true;
    problem = null;
    try {
      const input = { season: season !== l.season.key ? season : null, originalId: original?.id ?? null };
      const out = (await gql(UPDATE_SEASONAL_LINK, { id: l.id, input })).updateSeasonalLink;
      dialog.close();
      onsaved(out);
    } catch (err) {
      problem = seasonalMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} title="Change link" class="keeps-foot" {busy} guard={changed} onsubmit={save}>
  {#if link}
    <p class="ui-hint">A change sends <bdi>{clean(link.version?.name ?? 'the version')}</bdi> back to review. Its approvals are dropped.</p>
    <label class="adm-lv">
      <span class="l">Season</span>
      <span class="v">
        <select class="ui-input" bind:value={season}>
          {#each options as s (s.id)}<option value={s.key}>{clean(s.name)}</option>{/each}
        </select>
      </span>
    </label>
    <div class="adm-lv top">
      <span class="l">Version of<small>Now <bdi>{clean(link.original?.name ?? 'a deleted emote')}</bdi></small></span>
      <div class="v"><EmotePicker inline bind:value={original} label="New original" placeholder="Search emotes on cyex.tv" exclude={[link.version?.id ?? '', link.original?.id ?? '']} /></div>
    </div>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  {/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy || !changed}>{busy ? 'Saving…' : 'Save and re-review'}</button>
  {/snippet}
</Dialog>

<style>
  .ui-hint, .problem { margin: 0; }
  .problem { font-size: var(--t-small); color: var(--red); }
  .adm-lv.top { align-items: start; }
  .adm-lv .v > :global(*) { flex: 1 1 220px; min-width: 0; }
</style>
