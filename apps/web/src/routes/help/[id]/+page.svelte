<script lang="ts">
  // One help article: its text, its tags (each opens the list of articles with it), and what to
  // read next. The index lists the articles of the same topic.
  import '$lib/docs/docs.css';
  import Icon from '$lib/components/Icon.svelte';
  import Body from '$lib/help/Body.svelte';
  import HelpPanel from '$lib/help/HelpPanel.svelte';
  import ModifierGuide from '$lib/help/ModifierGuide.svelte';
  import Pictures from '$lib/help/Pictures.svelte';
  import { picturesOf } from '$lib/help/pictures';
  import { slotRules } from '$lib/sets/slots-live.svelte';
  import RailLayout from '$lib/shell/RailLayout.svelte';
  import { article, groupOf, related, summary } from '$lib/help/articles';

  let { data } = $props();
  const a = $derived(article(data.id)!);
  const g = $derived(groupOf(a));
  const next = $derived(related(a));
</script>

<svelte:head>
  <title>{a.title} - cyex.tv</title>
  <meta name="description" content={summary(a, undefined, slotRules())} />
  <meta property="og:title" content={a.title} />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<div class="docs help-article">
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="More in {g.title}">
      <a class="nav-item all" href="/help"><Icon name="arrow-left" size={14} />All articles</a>
      <nav class="nav-group" aria-labelledby="topic-h">
        <div class="nav-group-title" id="topic-h">{g.title}</div>
        {#each g.articles as x (x.id)}
          <a class="nav-item" class:active={x.id === a.id} aria-current={x.id === a.id ? 'page' : undefined} href="/help/{x.id}"><span class="nav-label keep"><span>{x.title}</span><span class="bold" aria-hidden="true">{x.title}</span></span></a>
        {/each}
      </nav>
    </aside>
    {/snippet}

    <div class="docs-split">
    <div class="docs-body" id="help-article" tabindex="-1">
      <nav class="crumbs" aria-label="Breadcrumb">
        <a href="/help">Help</a>{@render chev()}<a href="/help?topic={g.id}">{g.title}</a>
      </nav>
      <article>
        <header class="docs-title"><h1>{a.title}</h1></header>
        <section class="guide">
          <Body body={a.body} />
          <Pictures pictures={picturesOf(a.id)} />
          {#if a.id === 'emote-modifiers'}<ModifierGuide />{/if}
        </section>
      </article>
      <div class="tags" role="group" aria-label="Tags">
        {#each a.tags as t (t)}<a class="tag" href="/help?tag={encodeURIComponent(t)}">{t}</a>{/each}
      </div>
    </div>

    <HelpPanel>
      {#if next.length}
        <section class="dp-sec" aria-labelledby="hp-next">
          <h2 class="dp-label" id="hp-next">Related</h2>
          <ul class="dp-rows">
            {#each next as x (x.id)}<li><a class="dp-row" href="/help/{x.id}"><span>{x.title}</span>{@render chev()}</a></li>{/each}
          </ul>
        </section>
      {/if}
    </HelpPanel>
    </div>
  </RailLayout>
</div>

<style>
  .help-article .nav-item { padding-block: 8px; }
  .help-article .all { gap: 8px; margin-bottom: 14px; }
  .help-article .nav-label { white-space: normal; }
  .crumbs { display: flex; align-items: center; gap: 8px; margin-bottom: 14px; font-size: .86rem; color: var(--dim); }
  .crumbs a { color: var(--muted); text-decoration: none; }
  @media (hover: hover) { .crumbs a:hover { color: var(--text); text-decoration: underline; text-underline-offset: 3px; } }
  .crumbs svg { width: 9px; height: 9px; flex: none; }
  .help-article .docs-title { margin-bottom: 16px; }
  .help-article .docs-title h1 { margin: 0; font-size: clamp(1.5rem, 1.2rem + 1vw, 2rem); line-height: 1.2; text-wrap: balance; }
  .help-article section.guide { margin-bottom: 22px; }
  .help-article section.guide :global(:is(p, li)) { font-size: 1rem; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; max-width: var(--measure); padding-top: 18px; border-top: 1px solid var(--border); }
  .tag { display: inline-flex; align-items: center; min-height: 30px; padding: 0 11px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); color: var(--muted); font-size: .82rem; line-height: 1; text-decoration: none; transition: background-color var(--fast), color var(--fast); }
  @media (hover: hover) { .tag:hover { background: var(--surface-hover); color: var(--text); } }
  :global(html[data-input='touch']) .tag { min-height: 40px; }
  /* On a phone the article comes first: the topic's other articles are a tap away in the crumbs. */
  @media (max-width: 899.98px) { .help-article .docs-nav { display: none; } }
  @media (prefers-reduced-motion: reduce) { .tag { transition: none; } }
</style>
