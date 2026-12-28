<script lang="ts">
  // /help: search for the help articles, each on its own page (/help/<id>). One field looks in
  // titles, tags, other words for the same thing and the text, best match first; a tag or a topic
  // narrows the list. ?q=, ?tag= and ?topic= open the page that way, so a search can be shared. `/`
  // focuses the field (the palette leaves it to the page). An old one-page address
  // (/help#personal-set) goes on to its article.
  import '$lib/docs/docs.css';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import State from '$lib/components/State.svelte';
  import RailLayout from '$lib/shell/RailLayout.svelte';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { HELP_KEYS } from '$lib/docs/keys';
  import { loadSlotRules, slotRules } from '$lib/sets/slots-live.svelte';
  import HelpPanel from '$lib/help/HelpPanel.svelte';
  import { ARTICLES, fromHash, HELP, POPULAR, search, summary, SUPPORT, TAGS } from '$lib/help/articles';

  /** Tags shown before "All tags". */
  const FEW = 18;

  let field: HTMLInputElement;
  let query = $state('');
  let tag = $state('');
  let topic = $state('');
  let allTags = $state(false);
  let ready = $state(false);

  const found = $derived(search(query, { tag, group: topic }));
  const searching = $derived(!!query.trim());
  // A search lists by fit; without one the articles stand under their topics.
  const groups = $derived(HELP.map((g) => ({ ...g, articles: found.filter((a) => a.group === g.id) })).filter((g) => g.articles.length));
  const narrowed = $derived(searching || !!tag || !!topic);
  // The picked tag stays in sight when it is not one of the first.
  const tags = $derived(allTags ? TAGS : TAGS.filter((t, i) => i < FEW || t.tag === tag));

  onMount(() => void loadSlotRules());
  onMount(() => {
    const old = fromHash(location.hash);
    if (old) {
      void goto(`/help/${old}`, { replaceState: true });
      return;
    }
    const p = new URLSearchParams(location.search);
    query = p.get('q') ?? '';
    tag = TAGS.some((t) => t.tag === p.get('tag')) ? p.get('tag')! : '';
    topic = HELP.some((g) => g.id === p.get('topic')) ? p.get('topic')! : '';
    ready = true;
  });

  // The address keeps what was looked for; no history entry per key.
  $effect(() => {
    const want = { q: query.trim(), tag, topic };
    if (!ready) return;
    const url = new URL(location.href);
    for (const [k, v] of Object.entries(want)) {
      if (v) url.searchParams.set(k, v);
      else url.searchParams.delete(k);
    }
    if (url.href !== location.href) history.replaceState(history.state, '', url);
  });

  $effect(() => registerShortcuts(HELP_KEYS));

  function clear() {
    query = tag = topic = '';
    field.focus();
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape' && query) {
      e.preventDefault();
      query = '';
    }
  }
</script>

<svelte:head>
  <title>Help - cyex.tv</title>
  <meta name="description" content="Search the cyex.tv help articles: the browser extension, uploading, sets and channels, cosmetics, subscriptions and your account." />
  <meta property="og:title" content="Help" />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

{#snippet row(a: (typeof ARTICLES)[number])}
  <li>
    <a class="art" href="/help/{a.id}">
      <span class="art-title">{a.title}</span>
      <span class="art-text">{summary(a, 120, slotRules())}</span>
    </a>
  </li>
{/snippet}

<div class="docs help">
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="Help topics">
      <div class="nav-group" role="group" aria-labelledby="topics-h">
        <div class="nav-group-title" id="topics-h">Topics</div>
        <button type="button" class="nav-item" class:active={!topic} aria-pressed={!topic} onclick={() => (topic = '')}>
          <span class="nav-label keep"><span>All articles</span><span class="bold" aria-hidden="true">All articles</span></span><span class="n" aria-hidden="true">{ARTICLES.length}</span>
        </button>
        {#each HELP as g (g.id)}
          <button type="button" class="nav-item" class:active={topic === g.id} aria-pressed={topic === g.id} onclick={() => (topic = topic === g.id ? '' : g.id)}>
            <span class="nav-label keep"><span>{g.title}</span><span class="bold" aria-hidden="true">{g.title}</span></span><span class="n" aria-hidden="true">{g.articles.length}</span>
          </button>
        {/each}
      </div>
    </aside>
    {/snippet}

    <div class="docs-split">
    <div class="docs-body">
      <header class="docs-title">
        <div>
          <h1>Help</h1>
          <p>Search {ARTICLES.length} articles about cyex.tv.</p>
        </div>
      </header>

      <div class="nav-search big" class:has-value={!!query} role="search">
        <svg class="nav-search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-4-4" /></svg>
        <input bind:this={field} bind:value={query} onkeydown={onkey} type="search" enterkeyhint="search" placeholder="What do you need help with?" aria-label="Search help"
          aria-controls="help-results" autocomplete="off" autocapitalize="off" spellcheck="false" data-page-search />
        <button type="button" class="input-clear" aria-label="Clear" onclick={() => { query = ''; field.focus(); }}><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2L2 8" /></svg></button>
      </div>

      <div class="tags" role="group" aria-label="Tags">
        {#each tags as t (t.tag)}
          <button type="button" class="tag" aria-pressed={tag === t.tag} onclick={() => (tag = tag === t.tag ? '' : t.tag)}>{t.tag}</button>
        {/each}
        <button type="button" class="tag more" aria-expanded={allTags} onclick={() => (allTags = !allTags)}>{allTags ? 'Fewer tags' : 'All tags'}</button>
      </div>

      <p class="sr-only" role="status">{narrowed ? (found.length === 1 ? '1 article' : found.length ? `${found.length} articles` : 'No article matches') : ''}</p>

      <div id="help-results" tabindex="-1">
        {#if !found.length}
          <State title={searching ? `No article matches “${query.trim()}”.` : 'No article has both.'}>
            Try fewer or other words, or email <a class="link" href="mailto:{SUPPORT}">{SUPPORT}</a>.
            {#snippet actions()}<button type="button" class="btn btn-s" onclick={clear}>Clear search</button>{/snippet}
          </State>
        {:else if searching}
          <section class="topic" aria-labelledby="results-h">
            <h2 class="topic-h" id="results-h"><span>Results</span><span class="count" aria-hidden="true">{found.length}</span></h2>
            <ul class="arts">{#each found as a (a.id)}{@render row(a)}{/each}</ul>
          </section>
        {:else}
          {#each groups as g (g.id)}
            <section class="topic" aria-labelledby="g-{g.id}">
              <h2 class="topic-h" id="g-{g.id}"><span>{g.title}</span><span class="count" aria-hidden="true">{g.articles.length}</span></h2>
              <ul class="arts">{#each g.articles as a (a.id)}{@render row(a)}{/each}</ul>
            </section>
          {/each}
        {/if}
      </div>
    </div>

    <HelpPanel>
      <section class="dp-sec" aria-labelledby="hp-popular">
        <h2 class="dp-label" id="hp-popular">Popular</h2>
        <ul class="dp-rows">
          {#each POPULAR as a (a.id)}<li><a class="dp-row" href="/help/{a.id}"><span>{a.title}</span>{@render chev()}</a></li>{/each}
        </ul>
      </section>
    </HelpPanel>
    </div>
  </RailLayout>
</div>

<style>
  /* The topics are buttons in the index's rows. */
  .help .nav-item { width: 100%; border: 0; background: none; font-family: inherit; text-align: start; cursor: pointer; min-height: 32px; }
  .help .nav-item.active { background: var(--surface-hover); }
  .help .nav-label { flex: 1; }
  .help .n { flex: none; font-family: var(--font-mono); font-size: .7rem; font-weight: 500; color: var(--dim); font-variant-numeric: tabular-nums; }
  @media (hover: hover) { .help .nav-item:hover { background: var(--surface-hover); } }

  .help .docs-title { margin-bottom: 18px; }
  .help .big { margin-bottom: 14px; }
  .help .big input { height: 48px; padding: 0 48px 0 42px; font-size: 1rem; }
  .help .big .nav-search-icon { left: 14px; width: 17px; height: 17px; }

  .tags { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 26px; }
  .tag { min-height: 30px; padding: 0 11px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); color: var(--muted); font: inherit; font-size: .82rem; line-height: 1; cursor: pointer;
    transition: background-color var(--fast), color var(--fast); }
  @media (hover: hover) { .tag:hover { background: var(--surface-hover); color: var(--text); } }
  .tag[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  .tag.more { border-color: transparent; background: none; color: var(--text); }
  :global(html[data-input='touch']) .tag { min-height: 40px; }
  @media (forced-colors: active) { .tag[aria-pressed='true'] { background: Highlight; color: HighlightText; forced-color-adjust: none; } }

  #help-results:focus { outline: none; }
  .topic + .topic { margin-top: 32px; }
  .topic-h { display: flex; align-items: center; justify-content: space-between; min-height: 40px; margin: 0; border-bottom: 1px solid var(--border); font-size: .78rem; font-weight: 700; text-transform: uppercase; letter-spacing: .06em; color: var(--dim); }
  .count { font-family: var(--font-mono); font-size: 12px; font-weight: 500; letter-spacing: 0; font-variant-numeric: tabular-nums; }
  .arts { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 400px), 1fr)); column-gap: 24px; }
  .arts li { min-width: 0; border-bottom: 1px solid var(--border); }
  .art { display: grid; gap: 4px; align-content: start; height: 100%; padding: 14px 10px; margin-inline: -10px; border-radius: var(--radius); color: var(--text); text-decoration: none; transition: background-color var(--fast); }
  @media (hover: hover) { .art:hover { background: var(--row-hover); } }
  .art:focus-visible { outline-offset: -2px; }
  .art-title { font-weight: 600; line-height: 1.35; }
  .art-text { font-size: .86rem; line-height: 1.5; color: var(--muted); }

  /* On a phone the search comes first; the articles stand under their topics anyway. */
  @media (max-width: 899.98px) { .help .docs-nav { display: none; } }
  @media (prefers-reduced-motion: reduce) { .tag, .art { transition: none; } }
</style>
