<script lang="ts">
  // The Seasonal tab of an emote's page (ADR 0063; the approved prototype's emote screen): only
  // approved links whose version is listed ("served") show. First, on a version's own page, what it
  // is a version of; then one row per season (every season that takes links, empty ones saying so)
  // with its versions as tiles: picture, name, creator and a Report button. "Suggest a seasonal
  // version" opens the dialog for accounts the API allows (14 days old, good standing,
  // `seasonalPermit`); otherwise the button is off with the API's reason under it. Signed out it is
  // a link to sign in. A report hides the version at once, so its tile goes when the form closes.
  // `data` comes with the page (null when it didn't load: asked again here).
  import { onMount } from 'svelte';
  import { gql } from '$lib/api';
  import Dialog from '$lib/components/Dialog.svelte';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { ready } from '$lib/emote';
  import { clean } from '$lib/format';
  import { gqlRead } from '$lib/gql-read';
  import { quiet } from '$lib/quiet';
  import { SEASONAL_PERMIT, SEASONS } from '$lib/queries';
  import { session, signInBack } from '$lib/tool/session.svelte';
  import type { PageEmote } from './emote-page';
  import ReportForm from './ReportForm.svelte';
  import SuggestSeasonalDialog from './SuggestSeasonalDialog.svelte';
  import { LinkReport, permitReason, seasonalOf, seasonDates, seasonGroups, type EmoteSeasonal, type Season, type SeasonalPermit, type SeasonalSide } from './seasonal.svelte';

  type Props = { emote: PageEmote; data: EmoteSeasonal | null };
  let { emote: e, data = $bindable() }: Props = $props();
  const uid = $props.id();

  let failed = $state(false);
  async function load() {
    failed = false;
    const got = await seasonalOf(e);
    if (got) data = got;
    else failed = true;
  }
  let seasons = $state<Season[]>([]);
  onMount(() => {
    if (!data) void load();
    void quiet(gqlRead(SEASONS, {}).then((r) => (seasons = r.seasons)), 'seasons');
  });

  // Who may suggest: asked once the session is known; null until then (the button waits).
  let permit = $state<SeasonalPermit | null>(null);
  let permitFailed = $state(false);
  $effect(() => {
    if (!session.me) return;
    void quiet(gql(SEASONAL_PERMIT, {}).then((r) => (permit = r.seasonalPermit)), 'seasonal permit', () => (permitFailed = true));
  });
  const reason = $derived(permitReason(permit));
  const signedIn = $derived(!!session.me && !session.ended);

  const groups = $derived(data ? seasonGroups(seasons, data.versions) : []);
  const pickable = $derived(seasons.filter((s) => !s.retired));

  let suggest = $state<SuggestSeasonalDialog>();
  let reportDialog = $state<Dialog>();
  let reporting = $state<{ side: SeasonalSide; target: LinkReport } | null>(null);
  function report(side: SeasonalSide) {
    reporting = { side, target: new LinkReport(side.linkId, signedIn ? 'in' : 'out') };
    queueMicrotask(() => reportDialog?.open());
  }
  /** A reported version is hidden at once: its tile goes when the form closes. */
  function reportClosed() {
    if (reporting?.target.reported && data) {
      const gone = reporting.side.linkId;
      data = { ...data, versions: data.versions.filter((v) => v.linkId !== gone), versionOf: data.versionOf.filter((v) => v.linkId !== gone) };
    }
    reporting = null;
  }
</script>

{#snippet tile(side: SeasonalSide, label: string)}
  {@const v = side.emote}
  <li class="tile" data-testid="seasonal-tile">
    <a class="pic" href="/emotes/{encodeURIComponent(v.id)}" aria-label="{clean(v.name)}, {label}">
      <span class="art">{#if ready(v)}<EmotePicture emote={v} shown={52} />{/if}</span>
      <span class="nm"><bdi>{clean(v.name)}</bdi></span>
      {#if v.owner}<span class="by">by <bdi>{clean(v.owner.displayName)}</bdi></span>{/if}
    </a>
    <IconButton class="report" icon="flag" size="s" label="Report {clean(v.name)}" tip="bottom-end" onclick={() => report(side)} />
  </li>
{/snippet}

<div class="seasonal" data-testid="seasonal-tab">
  <div class="top">
    <p class="lead">Holiday versions of <bdi>{clean(e.name)}</bdi>. Every link is approved by hand, apart from the emote itself.</p>
    <div class="ask">
      {#if !signedIn}
        <a class="ui-btn secondary small" href={signInBack()}><Icon name="plus" size={14} />Sign in to suggest a version</a>
      {:else}
        <button class="ui-btn secondary small" type="button" disabled={!permit?.allowed || !pickable.length} aria-describedby={reason ? `${uid}-why` : undefined} onclick={() => suggest?.open()}>
          <Icon name="plus" size={14} />Suggest a seasonal version
        </button>
      {/if}
    </div>
  </div>
  {#if reason}<p class="why" id="{uid}-why" data-testid="permit-reason">{reason}</p>{:else if permitFailed}<p class="why">Couldn’t check whether you can suggest a version. Reload to try again.</p>{/if}

  {#if failed && !data}
    <Problem cause="server" onretry={load} home={{ href: '/search', label: 'Browse emotes' }} />
  {:else if !data}
    <State kind="loading" title="Loading seasonal versions…" />
  {:else}
    {#if data.versionOf.length}
      <section class="group of" aria-labelledby="{uid}-of">
        <div class="gh"><h3 id="{uid}-of">Version of</h3></div>
        <ul class="tiles">
          {#each data.versionOf as side (side.linkId)}{@render tile(side, `the emote this is the ${side.season.name} version of`)}{/each}
        </ul>
      </section>
    {/if}
    {#each groups as g (g.season.id)}
      {@const dates = seasonDates(g.season)}
      <section class="group" aria-labelledby="{uid}-{g.season.id}">
        <div class="gh">
          <h3 id="{uid}-{g.season.id}">{g.season.name}</h3>
          <span class="meta">{g.versions.length} {g.versions.length === 1 ? 'version' : 'versions'}{#if dates}{' · '}{dates}{/if}</span>
        </div>
        {#if g.versions.length}
          <ul class="tiles">
            {#each g.versions as side (side.linkId)}{@render tile(side, `${g.season.name} version`)}{/each}
          </ul>
        {:else}
          <p class="empty"><Icon name="image" size={16} />No {g.season.name} version yet.</p>
        {/if}
      </section>
    {:else}
      {#if !data.versionOf.length}<p class="empty"><Icon name="image" size={16} />No seasonal versions yet.</p>{/if}
    {/each}
  {/if}
</div>

{#if pickable.length && permit?.allowed}
  <SuggestSeasonalDialog bind:this={suggest} original={e} seasons={pickable} />
{/if}

{#if reporting}
  <Dialog bind:this={reportDialog} title="Report a seasonal version" class="report-seasonal" onclose={reportClosed}>
    <ReportForm viewer={reporting.target} name={reporting.side.emote.name} what="seasonal" oncancel={() => reportDialog?.close()} />
  </Dialog>
{/if}

<style>
  p, h3 { margin: 0; }
  :global(.report-seasonal) { width: min(440px, calc(100vw - 24px)); }
  .seasonal { display: grid; gap: 4px; min-width: 0; padding-top: 8px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; padding-bottom: 8px; }
  .lead { flex: 1 1 28ch; min-width: 0; font-size: var(--t-small); color: var(--muted); }
  .lead bdi { color: var(--text); font-weight: 600; }
  .ask { flex: none; }
  .ask :global(.ui-btn) { display: inline-flex; align-items: center; gap: 6px; }
  .why { margin: -4px 0 8px; font-size: var(--t-small); color: var(--muted); max-width: 72ch; }
  /* One row per season: its name and count on the left, the tiles on the right (the prototype). */
  .group { display: grid; grid-template-columns: 150px minmax(0, 1fr); gap: 16px; align-items: center; padding: 10px 0; border-top: 1px solid var(--border); }
  .gh { display: grid; gap: 4px; justify-items: start; min-width: 0; }
  .gh h3 { font-size: var(--t-ui); font-weight: 600; overflow-wrap: anywhere; }
  .meta { font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; }
  .tiles { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 8px; }
  .tile { position: relative; min-width: 0; }
  .pic { display: grid; justify-items: center; gap: 2px; padding: 14px 8px 10px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface);
    color: var(--text); text-align: center; transition: border-color var(--fast), background-color var(--fast); }
  .art { display: grid; place-items: center; height: 56px; margin-bottom: 6px; }
  .art :global(img) { display: block; max-height: 52px; width: auto; max-width: 104px; object-fit: contain; }
  .nm, .by { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nm { font-size: var(--t-ui); font-weight: 600; }
  .by { font-size: var(--t-fine); color: var(--muted); }
  .tile :global(.report) { position: absolute; top: 4px; right: 4px; }
  .empty { display: flex; align-items: center; gap: 8px; color: var(--dim); font-size: var(--t-small); }
  @media (hover: hover) { .pic:hover { border-color: var(--border-strong); background: var(--surface-hover); } }
  @media (max-width: 559.98px) {
    .group { grid-template-columns: minmax(0, 1fr); gap: 8px; }
    .gh { grid-auto-flow: column; justify-content: start; align-items: baseline; gap: 10px; }
  }
</style>
