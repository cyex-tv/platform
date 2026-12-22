<script lang="ts">
  // One sample block, as the cyex logs docs' CodePanel draws it. With `tabs` it is a language-switched request (the choice is shared by every
  // block on the page, see behaviour.ts); without, a single labelled block such as a response.
  type Tab = { lang: string; label: string; code: string };
  let {
    tabs,
    label = '',
    meta = '',
    code = '',
    ok = false,
    copy = 'Copy',
  }: { tabs?: Tab[]; label?: string; meta?: string; code?: string; ok?: boolean; copy?: string } = $props();
  // Ids tie each tab to its panel (aria-controls / aria-labelledby); unique per block.
  const uid = $props.id();
</script>

<div class="code-block">
  <div class="code-head">
    {#if tabs && tabs.length}
      <div class="lang-tabs" role="tablist" aria-label="Language">
        {#each tabs as t, i}
          <button type="button" role="tab" class="lang-tab" id="{uid}-tab-{t.lang}" data-lang={t.lang} aria-selected={i === 0} aria-controls="{uid}-panel-{t.lang}" tabindex={i === 0 ? 0 : -1}>{t.label}</button>
        {/each}
      </div>
    {:else}
      <div class="resp-head">
        {#if ok}<span class="status-pip ok" aria-hidden="true"></span>{/if}
        <span class="resp-status">{label}</span>{#if meta}<span class="resp-type">{meta}</span>{/if}
      </div>
    {/if}
    <button type="button" class="code-copy" aria-label={copy} title={copy}>
      <svg class="icon-copy" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path d="M7 3a2 2 0 00-2 2v8a2 2 0 002 2h6a2 2 0 002-2V7.414A2 2 0 0014.414 6L12 3.586A2 2 0 0010.586 3H7zm0 1.5h3V7a1 1 0 001 1h2.5v5a.5.5 0 01-.5.5H7a.5.5 0 01-.5-.5V5a.5.5 0 01.5-.5z"/><path d="M4 6.5a.75.75 0 00-.75.75V15A2.75 2.75 0 006 17.75h5.25a.75.75 0 000-1.5H6c-.69 0-1.25-.56-1.25-1.25V7.25A.75.75 0 004 6.5z"/></svg>
      <svg class="icon-done" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="M16.7 5.3a1 1 0 010 1.4l-7.5 7.5a1 1 0 01-1.4 0l-3.5-3.5a1 1 0 111.4-1.4l2.8 2.79 6.8-6.79a1 1 0 011.4 0z" clip-rule="evenodd"/></svg>
    </button>
  </div>
  {#if tabs && tabs.length}
    {#each tabs as t, i}
      <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
      <pre data-lang={t.lang} hidden={i > 0} role="tabpanel" id="{uid}-panel-{t.lang}" aria-labelledby="{uid}-tab-{t.lang}" tabindex="0"><code>{t.code}</code></pre>
    {/each}
  {:else}
    <pre><code>{code}</code></pre>
  {/if}
</div>
