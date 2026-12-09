<script lang="ts">
  // The queue's toolbar: the tabs, the search, and the one Filters popover that holds every filter.
  import type { ComponentProps } from 'svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import IconButton from '$lib/components/IconButton.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';

  type Option = { value: string; label: string };
  type Props = {
    tab: string;
    tabs: ComponentProps<typeof Segmented<string>>['options'];
    /** The address's search text, for the uploader list's key. */
    q: string;
    search: string;
    onsearch: () => void;
    filtersOpen: boolean;
    filtersSet: number;
    sort: string;
    desc: boolean;
    byText: boolean;
    resolved: boolean;
    origin: { region?: string | null; country?: string | null; script?: string | null };
    regionOptions: Option[];
    countryOptions: Option[];
    scriptOptions: Option[];
    uploader: string;
    topUploaders: (signal: AbortSignal) => Promise<Person[]>;
    loading: boolean;
    go: (next: Record<string, string | null>) => unknown;
    onclear: () => void;
    onrefresh: () => void;
  };
  let { tab, tabs, q, search = $bindable(), onsearch, filtersOpen = $bindable(), filtersSet, sort, desc, byText, resolved, origin, regionOptions, countryOptions, scriptOptions, uploader, topUploaders, loading, go, onclear, onrefresh }: Props = $props();
</script>

<div class="tb">
  <div class="tabs"><Segmented label="Queue" size="s" options={tabs} value={tab} onchange={(v) => go({ tab: v === 'pending' ? null : v, sort: null, order: null })} /></div>
  <div class="find-row ui-compact">
    <label class="adm-find find">
      <Icon name="search" size={15} />
      <span class="sr-only">Search by emote or uploader</span>
      <input class="ui-input" type="search" bind:value={search} oninput={onsearch} placeholder="Emote or uploader…" autocomplete="off" spellcheck="false" maxlength="100" />
    </label>
    <Popover label="Filters" align="end" width="320px" sheet bind:open={filtersOpen}>
      {#snippet trigger(props)}
        <button class="ui-btn secondary small ftoggle" type="button" {...props} aria-label={filtersSet ? `Filters, ${filtersSet} set` : 'Filters'}>
          <Icon name="sliders" size={15} /><span>Filters</span>{#if filtersSet}<span class="fc adm-num" aria-hidden="true">{filtersSet}</span>{/if}
        </button>
      {/snippet}
      <div class="fl ui-compact" id="review-filters">
      <label class="fr"><span class="ui-label">Sort</span>
        <select class="ui-input" aria-label="Sort" value={sort} onchange={(e) => go({ sort: e.currentTarget.value })}>
          <option value="uploaded">Upload date</option>
          {#if resolved}<option value="reviewed">Review date</option>{/if}
          <option value="uploader">Uploader</option>
          <option value="name">Name</option>
        </select>
      </label>
      <label class="fr"><span class="ui-label">Order</span>
        <select class="ui-input" aria-label="Order" value={desc ? 'desc' : 'asc'} onchange={(e) => go({ order: e.currentTarget.value })}>
          {#if byText}
            <option value="asc">A to Z</option>
            <option value="desc">Z to A</option>
          {:else}
            <option value="desc">Newest first</option>
            <option value="asc">Oldest first</option>
          {/if}
        </select>
      </label>
      <label class="fr"><span class="ui-label">Region</span>
        <select class="ui-input" aria-label="Region" value={origin.region ?? ''} onchange={(e) => go({ region: e.currentTarget.value || null })}>
          <option value="">Any region</option>
          {#each regionOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
      </label>
      <label class="fr"><span class="ui-label">Country</span>
        <select class="ui-input" aria-label="Country" value={origin.country ?? ''} onchange={(e) => go({ country: e.currentTarget.value || null })}>
          <option value="">Any country</option>
          {#each countryOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
      </label>
      <label class="fr"><span class="ui-label">Name script</span>
        <select class="ui-input" aria-label="Name script" value={origin.script ?? ''} onchange={(e) => go({ script: e.currentTarget.value || null })}>
          <option value="">Any script</option>
          {#each scriptOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
      </label>
        <div class="fr"><span class="ui-label">Uploader</span>
        <UserFilter label="Uploader" hideLabel placeholder="Any uploader" width="100%" value={uploader} onchange={(id) => go({ uploader: id || null })}
          top={topUploaders} topKey="{tab}|{q}" topLabel="Most uploads here" />
        </div>
      </div>
      {#snippet footer()}
        <button class="ui-btn ghost small" type="button" disabled={!filtersSet} onclick={onclear}>Clear filters</button>
      {/snippet}
    </Popover>
    <IconButton label="Refresh" icon="refresh" variant="outline" tip="bottom-end" disabled={loading} onclick={onrefresh} />
  </div>
</div>

<style>
  .tb { flex: 1 1 100%; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  .tabs { flex: 0 1 auto; min-width: 0; max-width: 100%; overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar { display: none; }
  .find-row { flex: 1 1 320px; display: flex; align-items: center; gap: 8px; min-width: 0; }
  .find { flex: 1 1 auto; min-width: 0; max-width: none !important; }
  .ftoggle { flex: none; }
  .fc { min-width: 18px; padding: 0 5px; border-radius: var(--radius-pill); background: var(--neutral-chip); font-size: 11px; line-height: 18px; text-align: center; }
  .fl { display: grid; gap: 8px; padding: 4px; }
  .fr { display: grid; grid-template-columns: 96px minmax(0, 1fr); align-items: center; gap: 8px; min-width: 0; }
  .fr > :global(*) { min-width: 0; }
  .fr select { padding-top: 0; padding-bottom: 0; }
  @media (max-width: 479.98px) { .ftoggle span:not(.fc) { display: none; } }
</style>
