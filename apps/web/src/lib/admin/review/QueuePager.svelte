<script lang="ts">
  import { count } from '$lib/format';

  type Props = { pages: number; pageNo: number; perPage: number; total: number; loading: boolean; go: (next: Record<string, string | null>) => unknown };
  let { pages, pageNo, perPage, total, loading, go }: Props = $props();
</script>

{#if pages > 1}
  <nav class="adm-pager" aria-label="Queue pages">
    <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1 || loading} onclick={() => go({ page: pageNo > 2 ? String(pageNo - 1) : null })}>Previous</button>
    <span class="ui-hint ui-num">{count((pageNo - 1) * perPage + 1)}-{count(Math.min(total, pageNo * perPage))} of {count(total)}</span>
    <button class="ui-btn secondary small" type="button" disabled={pageNo >= pages || loading} onclick={() => go({ page: String(pageNo + 1) })}>Next</button>
  </nav>
{:else}
  <p class="adm-pager total">{count(total)} {total === 1 ? 'upload' : 'uploads'}</p>
{/if}

<style>
  .total { margin-top: 16px; }
</style>
