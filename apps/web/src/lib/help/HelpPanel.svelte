<script lang="ts">
  // The right panel of /help and of an article: whatever the page puts first, then whether the
  // service is up (asked once per page), and where to write to.
  import { onMount, type Snippet } from 'svelte';
  import { apiUrl } from '$lib/api';
  import { checkStatus, statusText, SUPPORT } from './articles';

  let { children }: { children?: Snippet } = $props();
  let status = $state<'checking' | 'ok' | 'down'>('checking');
  onMount(() => {
    void checkStatus(apiUrl()).then((ok) => (status = ok ? 'ok' : 'down'));
  });
</script>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<aside class="dp-panel" aria-label="Help panel">
  {@render children?.()}
  <section class="dp-sec" aria-labelledby="hp-contact">
    <h2 class="dp-label" id="hp-contact">Still need help?</h2>
    <ul class="dp-rows">
      <li><a class="dp-row" href="mailto:{SUPPORT}"><span>{SUPPORT}</span>{@render chev()}</a></li>
      <li><a class="dp-row" href="/help/report-a-bug"><span>Report a bug</span>{@render chev()}</a></li>
      <li><a class="dp-row" href="/takedowns"><span>Takedowns</span>{@render chev()}</a></li>
    </ul>
  </section>
  <section class="dp-sec" aria-labelledby="hp-status">
    <h2 class="dp-label" id="hp-status">Status</h2>
    <div class="dp-fact" class:ok={status === 'ok'} class:down={status === 'down'} role="status">
      <span class="dp-state"><span class="dp-dot" aria-hidden="true"></span>{statusText(status)}</span>
      <a href="{apiUrl()}/health/ready" rel="noopener">API status</a>
    </div>
  </section>
  <section class="dp-sec" aria-labelledby="hp-policies">
    <h2 class="dp-label" id="hp-policies">Policies</h2>
    <ul class="dp-rows">
      <li><a class="dp-row" href="/guidelines"><span>Emote guidelines</span>{@render chev()}</a></li>
      <li><a class="dp-row" href="/terms"><span>Terms of service</span>{@render chev()}</a></li>
      <li><a class="dp-row" href="/privacy"><span>Privacy policy</span>{@render chev()}</a></li>
    </ul>
  </section>
</aside>
