<script lang="ts">
  // The head of an admin page, the browse page's way: the one page title with its count beside it
  // on the baseline ("Badges  12 badges"), the page's actions at the right, and under it one slim
  // toolbar row (tabs, search, filters, sort) over the list. No sentence of explanation: the
  // list says what the page is. An optional back link sits above the title.
  //   <Bar title="Badges" count="12 badges">{#snippet tools()}…{/snippet}{#snippet actions()}…{/snippet}</Bar>
  import type { Snippet } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';

  type Props = {
    title: string;
    /** The count or status beside the title (mono numbers), text or markup. */
    count?: string | Snippet | null;
    back?: { href: string; label: string };
    actions?: Snippet;
    /** The toolbar row under the title: tabs, search, filters, sort. */
    tools?: Snippet;
    /** The title is a name (an account's, a role's): keep its direction. */
    name?: boolean;
  };
  let { title, count = null, back, actions, tools, name = false }: Props = $props();
</script>

<header class="bar">
  {#if back}<a class="back" href={back.href}><Icon name="arrow-left" size={14} />{back.label}</a>{/if}
  <div class="row">
    <div class="t">
      <h1 class:name>{#if name}<bdi>{title}</bdi>{:else}{title}{/if}</h1>
      {#if count}<p class="c" aria-live="polite">{#if typeof count === 'string'}{count}{:else}{@render count()}{/if}</p>{/if}
    </div>
    {#if actions}<div class="acts">{@render actions()}</div>{/if}
  </div>
  {#if tools}<div class="adm-toolbar tools">{@render tools()}</div>{/if}
</header>

<style>
  .bar { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; margin-bottom: 12px; min-width: 0; }
  .back { display: inline-flex; align-items: center; gap: 6px; width: fit-content; min-height: 28px; font-size: var(--t-small); font-weight: 600; color: var(--muted); text-decoration: none; }
  .row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; min-height: 40px; }
  .t { display: flex; align-items: baseline; gap: 12px; min-width: 0; }
  h1 { margin: 0; font-size: var(--t-page); font-weight: 600; line-height: 1.25; letter-spacing: -.02em; min-width: 0; overflow-wrap: anywhere; }
  h1.name { overflow: clip; }
  .c { margin: 0; font-family: var(--font-mono); font-size: var(--t-fine); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .c :global(b) { color: var(--text); font-weight: 600; }
  .acts { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  /* An outlined button beside a filled one: with the faint edge it looked smaller, so it has the edge of the fields under it. */
  .acts > :global(.ui-btn.secondary:not(:hover)) { border-color: var(--field-border); }
  /* The toolbar wraps; tabs in it scroll sideways inside it instead of widening the page. */
  .tools { min-width: 0; border-bottom: 1px solid var(--border); }
  .tools > :global(div.row) { flex: 1 1 auto; min-width: 0; }
  /* A row of link tabs draws its own hairline under the words: the toolbar's would be a second one. */
  .tools:has(> :global(div.row > nav.tabs)) { border-bottom: 0; padding-bottom: 0; }
  .tools > :global(nav.tabs) { min-width: 0; max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; }
  .tools > :global(nav.tabs)::-webkit-scrollbar { display: none; }
  @media (hover: hover) { .back:hover { color: var(--text); } }
</style>
