<script lang="ts">
  // /takedowns: how to report infringing, personal, or illegal content and what happens when an
  // emote is taken down. Replaces the external link to docs/takedown.md with a native page using
  // the shared cyex docs layout (like /guidelines, /terms, and /privacy).
  import '$lib/docs/docs.css';
  import { onMount } from 'svelte';
  import { initDocs } from '$lib/docs/behaviour';
  import Prose from '$lib/docs/Prose.svelte';
  import { paragraphs, type Segment } from '$lib/docs/example';
  import RailLayout from '$lib/shell/RailLayout.svelte';

  type Section = { id: string; title: string; paras: Segment[][] };
  const sec = (id: string, title: string, body: string): Section => ({ id, title, paras: paragraphs(body) });

  const SECTIONS: Section[] = [
    sec(
      'report',
      'Report on cyex.tv',
      `If you have a cyex.tv account and see an emote that breaks our [Emote guidelines](/guidelines), open its page and select Report with a short reason. Moderators review open reports in order. Profile pictures, offline screens and seasonal versions can be reported the same way.`,
    ),
    sec(
      'request',
      'Send a takedown request',
      `For copyright claims, unauthorized photos or personal information, or illegal content, email abuse@cyex.tv and include:

The emote page URL (\`https://cyex.tv/emotes/<id>\`) or CDN URL (\`https://cdn.cyex.tv/emotes/<hash>/…\`).

What’s wrong. For copyright claims, identify the original work and confirm that you hold the rights or are authorized to act for the rights holder.

Your name and email address, so we can reach you (not needed for child sexual abuse material), and a sentence that you believe in good faith that what you tell us is accurate and complete.

We confirm that we got it, usually respond within a few days, act faster on urgent or illegal material, and tell you what we decided.`,
    ),
    sec(
      'effect',
      'What happens on takedown',
      `When staff take an emote down, it happens in one step and is recorded in the audit log:

Every emote sharing that file is removed from all channel and personal sets live across connected clients. The files are deleted from storage and purged from the CDN cache; backups lose them later. Both the file hash and perceptual hash are blocklisted so the picture and near-copies can’t be re-uploaded.

The emote’s owner gets a notification, with the reason if our staff gave one. Repeat or severe violations can lead to upload restrictions or an account block.`,
    ),
    sec(
      'mistakes',
      'Mistakes and counter-notices',
      `If an emote you uploaded was taken down by mistake, or you believe a copyright claim doesn’t apply, email abuse@cyex.tv with the emote ID and any supporting details so we can review it. The same goes if you reported something and don’t agree with our answer: reply to us and a person looks at it again. You can also go to court.`,
    ),
  ];

  // The index groups the sections like the other docs pages do.
  const pick = (ids: string[]) => SECTIONS.filter((s) => ids.includes(s.id));
  const GROUPS = [
    { title: 'Reporting', sections: pick(['report', 'request']) },
    { title: 'After a takedown', sections: pick(['effect', 'mistakes']) },
  ];

  let root: HTMLDivElement;
  onMount(() => initDocs(root, { filter: false }));
</script>

<svelte:head>
  <title>Takedowns - cyex.tv</title>
  <meta name="description" content="How to request an emote takedown on cyex.tv for copyright, privacy, or illegal content, and what happens when content is removed." />
  <meta property="og:title" content="Takedowns" />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<div class="docs legal" bind:this={root}>
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="Takedowns index">
      <details class="nav-toc">
        <summary>Contents</summary>
        <nav class="nav-scroll" aria-label="Contents">
          {#each GROUPS as g (g.title)}
            <div class="nav-group">
              <div class="nav-group-title"><span class="group-name" title={g.title}>{g.title}</span><span class="group-count" aria-hidden="true">{g.sections.length}</span></div>
              {#each g.sections as s (s.id)}
                <a class="nav-item" href="#{s.id}"><span class="nav-label">{s.title}</span></a>
              {/each}
            </div>
          {/each}
        </nav>
      </details>
    </aside>
    {/snippet}

    <div class="docs-split">
    <div class="docs-body" id="takedowns-body" tabindex="-1">
      <header class="docs-title">
        <div>
          <h1>Takedowns</h1>
          <p>How to request removal of copyrighted work, personal images, or illegal content on cyex.tv.</p>
        </div>
      </header>

      {#each SECTIONS as s, i (s.id)}
        <section class="guide rule" id={s.id} aria-labelledby="{s.id}-title">
          <p class="num" aria-hidden="true">Section {i + 1}</p>
          <h2 id="{s.id}-title">{s.title}</h2>
          <Prose paras={s.paras} />
        </section>
      {/each}

      <p class="docs-end">Direct contact for takedowns and legal requests: <a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a>.</p>
    </div>

    <aside class="dp-panel" aria-label="Takedowns summary">
      <section class="dp-sec" aria-labelledby="td-glance">
        <h2 class="dp-label" id="td-glance">At a glance</h2>
        <dl class="dp-facts">
          <div class="dp-fact"><dt>Email</dt><dd><a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a></dd></div>
          <div class="dp-fact"><dt>Response</dt><dd>Within a few days</dd></div>
          <div class="dp-fact"><dt>Removal</dt><dd>Live across all sets</dd></div>
          <div class="dp-fact"><dt>Re-uploads</dt><dd>Hash-blocked</dd></div>
        </dl>
      </section>
      <section class="dp-sec" aria-labelledby="td-more">
        <h2 class="dp-label" id="td-more">Related</h2>
        <ul class="dp-rows">
          <li><a class="dp-row" href="/guidelines"><span>Emote guidelines</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/terms"><span>Terms of service</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/privacy"><span>Privacy policy</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/help"><span>Help</span>{@render chev()}</a></li>
        </ul>
      </section>
    </aside>
    </div>
  </RailLayout>
</div>

<style>
  .legal .rule { max-width: var(--measure); margin: 0; padding: 22px 0; border-bottom: 1px solid var(--border); }
  .legal .rule:first-of-type { border-top: 1px solid var(--border); }
  .legal .num { margin: 0 0 4px; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; text-transform: uppercase; letter-spacing: .06em; color: var(--dim); font-variant-numeric: tabular-nums; }
  .legal .rule h2 { margin: 0 0 10px; }
  .legal .rule :global(p:not(.num)) { margin: 0 0 10px; line-height: 1.65; color: var(--muted); }
  .legal .rule :global(p:last-child) { margin-bottom: 0; }
</style>
