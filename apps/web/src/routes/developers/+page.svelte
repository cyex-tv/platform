<script lang="ts">
  // /developers: the cyex.tv API, laid out and behaving as the cyex logs API docs do (the logs
  // frontend's Docs.svelte, DocsSidebar, OperationBlock, CodePanel and GuideSections), in cyex.tv's
  // colours. Guides first, then the REST endpoints from openapi.json, the event socket, and GraphQL
  // from schema.graphql. Every group is always open. The GraphQL groups are drawn on the client as
  // the reader nears them (sized stubs hold their place); behaviour.ts adds the scroll-spy, the
  // following index, the filter, the sample tabs and the # links.
  import '$lib/docs/docs.css';
  import { initDocs } from '$lib/docs/behaviour';
  import { lazyGroups } from '$lib/docs/lazy-groups';
  import { isLazy } from '$lib/docs/lazy';
  import RailLayout from '$lib/shell/RailLayout.svelte';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { DOCS_KEYS } from '$lib/docs/keys';
  import Code from '$lib/docs/Code.svelte';
  import Inline from '$lib/docs/Inline.svelte';
  import Prose from '$lib/docs/Prose.svelte';
  import RestOpView from '$lib/docs/RestOpView.svelte';
  import { guides } from '$lib/docs/guides';
  import { socketClient, socketExample, socketFrames, socketTopics, socketUrl } from '$lib/docs/events';
  import { paragraphs } from '$lib/docs/example';
  import { base } from '$app/paths';
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import type { PageProps } from './$types';

  let { data }: PageProps = $props();
  let root: HTMLDivElement;

  // Anchors of the old /developers/reference guides, so links into them still land.
  const OLD: Record<string, string> = { basics: 'start-here', pictures: 'emotes-and-files' };

  $effect(() => {
    const alias = OLD[decodeURIComponent(location.hash.slice(1))];
    if (alias) location.replace(`#${alias}`);
    const lazy = lazyGroups(root, data.known, data.base, base);
    const stop = initDocs(root, { load: lazy.load, setHash: (hash) => replaceState(hash, page.state) });
    return () => {
      stop();
      lazy.destroy();
    };
  });
  $effect(() => registerShortcuts(DOCS_KEYS));

  const wsHost = $derived(socketUrl.replace(/\/v1\/events$/, ''));
</script>

<svelte:head>
  <noscript><style>.docs section.stub { display: none; } .docs .nav-kbd { display: none; }</style></noscript>
  <title>API - cyex.tv</title>
  <meta name="description" content="The cyex.tv API: public reads for chat clients, GraphQL, and live events, with every endpoint, parameter and response." />
  <meta property="og:title" content="API reference" />
</svelte:head>

<div class="docs api" bind:this={root}>
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="API index">
      <div class="nav-search">
        <svg class="nav-search-icon" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M9 3.5a5.5 5.5 0 100 11 5.5 5.5 0 000-11zM2 9a7 7 0 1112.452 4.391l3.328 3.329a.75.75 0 11-1.06 1.06l-3.329-3.328A7 7 0 012 9z" clip-rule="evenodd" /></svg>
        <input type="text" placeholder="Find an endpoint" aria-label="Find an endpoint" autocomplete="off" autocapitalize="off" spellcheck="false" />
        <kbd class="nav-kbd" aria-hidden="true">Ctrl K</kbd>
        <button type="button" class="input-clear" tabindex="-1" aria-label="Clear field" title="Clear"><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5l5 5M7.5 2.5l-5 5" /></svg></button>
      </div>
      <nav class="nav-scroll" aria-label="Contents">
        <div class="nav-group">
          <div class="nav-group-title">Guides</div>
          {#each guides as g}
            <a class="nav-item guide" href="#{g.id}" data-search={g.search}>{g.title}</a>
          {/each}
        </div>
        {#each data.nav as g}
          <div class="nav-group">
            <div class="nav-group-title">{g.title}</div>
            {#each g.entries as e}
              <a class="nav-item" href="#{e.id}" data-search={e.search}><span class="nav-method {e.cls}">{e.chip}</span><span class="nav-label">{e.label}</span></a>
            {/each}
          </div>
        {/each}
        <div class="nav-empty" hidden></div>
        <p class="sr-only" role="status" data-filter-status></p>
      </nav>
    </aside>
    {/snippet}

    <div class="docs-body" id="api-contents" tabindex="-1">
      <header class="docs-title">
        <div class="docs-title-text">
          <h1>API</h1>
          <p>The cyex.tv API at <code>{data.base}</code>. Reads are public.</p>
        </div>
        <span class="docs-stat">
          <span class="docs-stat-label">REST</span><span class="docs-stat-count">{data.restCount}</span>
          <span class="docs-stat-label">GraphQL</span><span class="docs-stat-count">{data.gqlCount}</span>
        </span>
      </header>

      {#each guides as g}
        <section class="guide" id={g.id}>
          <h2>{g.title}<a class="hash-link" href="#{g.id}" aria-label="Link to {g.title}">#</a></h2>
          {#each g.blocks as b}
            {#if b.t === 'lede'}
              <Prose paras={b.text} class="guide-lede" />
            {:else if b.t === 'p'}
              <Prose paras={b.text} />
            {:else if b.t === 'ol'}
              <ol>{#each b.items as item}<li><Inline paras={item} /></li>{/each}</ol>
            {:else if b.t === 'ul'}
              <ul>{#each b.items as item}<li><Inline paras={item} /></li>{/each}</ul>
            {:else if b.t === 'base'}
              <div class="base-url" class:rows={b.rows.length > 1}>
                {#each b.rows as [label, url]}<span class="base-url-label">{label}</span><code>{url}</code>{/each}
              </div>
            {:else if b.t === 'fmt'}
              <div class="fmt-grid" class:wide={!b.plain && b.rows.some(([k]) => k.length > 16)}>
                {#each b.rows as [k, v]}<div class="fmt">{#if b.plain}<b>{k}</b>{:else}<code>{k}</code>{/if}<span><Inline paras={v} /></span></div>{/each}
              </div>
            {:else if b.t === 'codes'}
              <div class="codes-wrap"><table class="codes">
                <thead><tr><th>Code</th><th>Meaning</th><th>When</th></tr></thead>
                <tbody>{#each b.rows as r (r.code)}<tr id="code-{r.code}"><td><code>{r.code}</code></td><td>{r.meaning}</td><td>{r.when}</td></tr>{/each}</tbody>
              </table></div>
            {:else if b.t === 'note'}
              <div class="note"><Prose paras={b.text} /></div>
            {:else if b.t === 'pre'}
              <pre><code>{b.code}</code></pre>
            {/if}
          {/each}
        </section>
      {/each}

      {#each data.nav as g}
        <div class="op-group" id={g.id}>
          <h2 class="op-group-title">{g.title}</h2>
          {#if isLazy(g.id)}
            <!-- Drawn on the client as the reader nears it: one sized stub per section until then. -->
            <div class="op-group-body" data-lazy={g.id}>
              <noscript><p class="op-desc">This section needs JavaScript. The full reference is in <a href="https://github.com/cyex-tv/platform/blob/main/schema/schema.graphql">schema.graphql</a>.</p></noscript>
              {#each g.entries as e}<section class="op stub" id={e.id} data-h={e.h?.join(',')} style={e.h ? `--h:${e.h[0]}px;--hn:${e.h[1]}px` : undefined}></section>{/each}
            </div>
          {:else if g.id === 'live'}
            <section class="op" id="ws-events">
              <div class="op-main">
                <div class="op-head">
                  <span class="method m-ws">WS</span>
                  <h3 class="op-title">Event socket<a class="hash-link" href="#ws-events" aria-label="Link to Event socket">#</a></h3>
                </div>
                <div class="op-path"><span class="op-host">{wsHost}</span>/v1/events</div>
                <p class="op-desc">One connection carries multiple subscriptions that you can change without reconnecting. Every frame is JSON (<code>{'{'} "op": "…", "d": {'{'} … {'}'} {'}'}</code>), so clients don’t need a GraphQL library. GraphQL clients get the same events from <a href="#gql-subscription-events">the events subscription</a>.</p>

                <div class="param-group">
                  <div class="param-group-title">Topics</div>
                  {#each socketTopics as [topic, d]}
                    <div class="param"><div class="param-sig"><code class="param-name">{topic}</code></div><div class="param-desc"><Inline paras={paragraphs(d)} /></div></div>
                  {/each}
                </div>

                <div class="param-group">
                  <div class="param-group-title">Frames</div>
                  {#each socketFrames as [dir, op, d]}
                    <div class="param">
                      <div class="param-sig"><code class="param-name">{op}</code><span class="param-type">{dir}</span></div>
                      <div class="param-desc"><Inline paras={paragraphs(d)} /></div>
                    </div>
                  {/each}
                </div>

                <div class="param-group">
                  <div class="param-group-title">Event types</div>
                  {#each data.events as e}
                    <div class="param"><div class="param-sig"><code class="param-name">{e.wire}</code></div>{#if e.description.length}<div class="param-desc"><Inline paras={e.description} /></div>{/if}</div>
                  {/each}
                </div>

                <div class="param-group">
                  <div class="param-group-title">Resume</div>
                  <p class="op-desc">After reconnecting, send <code>resume</code> with your previous <code>session_id</code> and the last event <code>id</code> you received to replay missed events for those topics from the last 24 hours. Anything older returns <code>resync</code>, meaning you should refetch your current state.</p>
                </div>

                <div class="param-group">
                  <div class="param-group-title">Responses</div>
                  <div class="resp-row"><span class="status-pip ok"></span><code class="resp-code">101</code><span class="resp-desc">Switching protocols: the socket is open and <code>hello</code> follows.</span></div>
                  <div class="resp-row"><span class="status-pip err"></span><code class="resp-code">429</code><span class="resp-desc">Over 60 connections a minute from this IP.</span></div>
                </div>
              </div>
              <div class="op-aside">
                <div class="code-panel">
                  <Code label="Client" meta="JavaScript" code={socketClient} copy="Copy client" />
                  <Code label="Frames" meta="→ sent, ← received" code={socketExample} copy="Copy frames" />
                </div>
              </div>
            </section>
          {:else}
            {#each data.rest[g.id] ?? [] as op (op.id)}<RestOpView {op} base={data.base} />{/each}
          {/if}
        </div>
      {/each}

      <footer class="docs-end">
        <a href="https://github.com/cyex-tv/platform/blob/main/openapi/openapi.json">openapi.json</a> · <a href="https://github.com/cyex-tv/platform/blob/main/schema/schema.graphql">schema.graphql</a> · <a href="https://github.com/cyex-tv/platform">Source</a>
      </footer>
    </div>
  </RailLayout>
</div>
