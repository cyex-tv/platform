<script lang="ts">
  import { apiUrl } from '$lib/api';
  import { onMount } from 'svelte';
  import { count, clean } from '$lib/format';
  import Segmented from '$lib/components/Segmented.svelte';
  import Section from '$lib/components/Section.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { totals, requestBook, type Action, type Book } from './usage';

  let { channel, label }: { channel: string; label: string } = $props();
  let book = $state.raw<Book | null>();
  let source = $state('channel');
  let busy = $state(false);
  let error = $state(false);
  let range = $state('7');
  let filter = $state('');
  let limit = $state(10);
  let asc = $state(false);
  let now = $state(Date.now());
  const stats = $derived(book && totals(book, Number(range), now));
  const matches = $derived(stats?.ranked.filter((h) => h.name.toLowerCase().includes(filter.toLowerCase())) ?? []);
  const shown = $derived(asc ? [...matches].reverse() : matches);
  const peak = $derived(Math.max(1, ...(stats?.daily.map((d) => d.count) ?? [])));
  const date = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', timeZone: 'UTC' });
  const day = (d: number) => date.format(d * 86400000);

  async function shared(action: Action): Promise<Book | null> {
    try {
      const res = await fetch(apiUrl() + '/v1/usage/dashboard', {
        method:'POST', credentials:'include', cache:'no-store', headers:{'Content-Type':'application/json'},
        body:JSON.stringify({channel,action}), signal: AbortSignal.timeout(10000),
      });
      if (!res.ok) return null;
      const data: Book & {active:boolean} = await res.json();
      return {enabled:data.enabled,days:data.days,last:data.active ? Date.now() : 0};
    } catch { return null; }
  }
  function switchSource(next:string) {
    if (busy || source === next) return;
    source = next;
    book = undefined;
    filter = '';
    limit = 10;
    error = false;
    void read();
  }
  async function read(action: Action = 'read') {
    if (busy) return;
    busy = true;
    const next = source === 'channel' ? await shared(action) : await requestBook(channel, action);
    now = Date.now();
    error = !next && !!book;
    if (!error) book = next;
    busy = false;
  }
  onMount(() => {
    void read();
    const timer = setInterval(() => { if (book?.enabled && !document.hidden) void read(); }, 30000);
    return () => clearInterval(timer);
  });
</script>

<Section title="Emote usage" lead={label + ' · cyexTV channel emotes'}>
  {#snippet actions()}
    <Segmented label="Date range" size="s" options={[{value:'7',label:'7 days'},{value:'30',label:'30 days'}]}
      value={range} onchange={(v) => { range = v; limit = 10; }} />
  {/snippet}
  <div class="tools">
    <Segmented label="Count source" size="s" options={[{value:'channel',label:'Channel estimate'},{value:'local',label:'This browser'}]}
      value={source} onchange={switchSource} />
  </div>
  {#if source === 'channel'}
    <p class="ui-hint"><strong>These counts can be incomplete.</strong> One opted-in viewer at a time counts your active cyexTV channel emotes in new live messages. Another available viewer takes over when they leave. Gaps, chat filters and delayed reports can change the totals.</p>
    <p class="ui-hint">Only emote totals are kept for the last 30 days, grouped by UTC day. No chat text or viewer names. To contribute, turn on “Help count channel emotes” in the extension’s Emotes settings.</p>
  {/if}
  {#if book === undefined}
    <p class="ui-hint" role="status">Loading counts…</p>
  {:else if !book && source === 'channel'}
    <p>Channel counts are unavailable. Sign in as the channel owner or check again.</p>
    <button class="ui-btn secondary" disabled={busy} onclick={() => read()}>Check again</button>
  {:else if !book}
    <p>To count emotes, <a href="/#extension">install or update the cyexTV extension</a> in this browser and reload this page.</p>
    <button class="ui-btn secondary" disabled={busy} onclick={() => read()}>Check again</button>
  {:else if stats}
    <div class="tools">
      <span class="status" class:live={book.enabled && now - book.last < 35000}>
        {book.enabled ? (now - book.last < 35000 ? 'Counting' : source === 'channel' ? 'Waiting for a reporter' : 'Waiting for chat') : book.days.length ? 'Paused' : 'Off'}
      </span>
      <button class="ui-btn secondary" disabled={busy} onclick={() => read(book?.enabled ? 'pause' : 'start')}>
        {book.enabled ? 'Pause counting' : book.days.length ? 'Resume counting' : 'Start counting'}
      </button>
      {#if book.days.length}
        <Confirm label="Clear history" confirm="Click again to clear and stop counting" {busy} onconfirm={() => read('clear')} />
      {/if}
    </div>
    {#if error}<p role="alert" class="ui-error">Couldn’t update these counts. Showing the last result.</p>{/if}
    {#if source === 'local'}<p class="ui-hint">Counts new emotes shown while you have this channel’s live chat open with the extension. Only totals from this browser appear here. No messages or viewer names are saved. Days start at midnight UTC. Counts can be incomplete.</p>{/if}
    {#if stats.total}
      <div class="metrics">
        <div><b>{count(stats.total)}</b>Uses</div>
        <div><b>{count(stats.ranked.length)}</b>Emotes</div>
        <div><b><bdi>{clean(stats.ranked[0].name)}</bdi></b>Most used</div>
      </div>
      <div class="chart" aria-label="Daily counts" role="list">
        {#each stats.daily as d (d.day)}
          <div class="bar" role="listitem" aria-label="{day(d.day)} · {count(d.count)}" title="{day(d.day)} · {count(d.count)}">
            <span style:height="{100*d.count/peak}%"></span>
          </div>
        {/each}
      </div>
      <div class="axis"><span>{day(stats.daily[0].day)}</span><span>{day(stats.daily[stats.daily.length-1].day)}</span></div>
      <div class="tools">
        <input class="ui-input" type="search" aria-label="Filter emotes" placeholder="Find an emote…" bind:value={filter} oninput={() => limit = 10} />
        <button class="ui-btn secondary" onclick={() => asc = !asc}>{asc ? 'Least used first ↑' : 'Most used first ↓'}</button>
      </div>
      {#each shown.slice(0,limit) as hit (hit.id)}
        <a class="rank" href="/emotes/{encodeURIComponent(hit.id)}"><bdi>{clean(hit.name)}</bdi>
          <span class="track"><span style:width="{100*hit.count/stats.ranked[0].count}%"></span></span>
          <strong>{count(hit.count)}</strong>
        </a>
      {:else}
        <p>No matching emotes in this period.</p>
      {/each}
      {#if shown.length > limit}<button class="ui-btn secondary" onclick={() => limit += 20}>Show more</button>{/if}
    {:else if book.enabled || book.days.length}
      <p>No uses recorded in the last {range} days.</p>
    {/if}
  {/if}
</Section>

<style>
  .tools,.metrics,.axis,.chart { display:flex; align-items:center; gap:12px; }
  .tools { flex-wrap:wrap; padding-block:12px; }
  input { flex:1; min-width:120px; }
  .metrics { align-items:flex-start; border-block:1px solid var(--border); margin:18px 0; padding:14px 0; }
  .metrics div { flex:1; min-width:0; color:var(--dim); font-size:var(--t-small); }
  .metrics b { display:block; color:var(--text); font-size:1.25rem; }
  .metrics b,.rank bdi { white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .chart { height:88px; gap:4px; align-items:end; border-bottom:1px solid var(--border); }
  .bar { flex:1; height:100%; display:flex; flex-direction:column; justify-content:end; }
  .bar span,.track span { background:var(--muted); display:block; }
  .bar:hover span,.rank:hover .track span { background:var(--accent-text); }
  .axis { justify-content:space-between; font-size:var(--t-small); color:var(--dim); margin:6px 0 12px; }
  .rank { display:grid; align-items:center; grid-template-columns:minmax(0,1fr) 40% minmax(54px,auto); gap:12px; min-height:40px; border-top:1px solid var(--border); color:var(--text); }
  .rank strong { text-align:right; font-variant-numeric:tabular-nums; }
  .track { background:var(--border); height:4px; }
  .track span { height:100%; }
  .status { margin-right:auto; color:var(--dim); }
  .live { color:var(--accent-text); }
</style>
