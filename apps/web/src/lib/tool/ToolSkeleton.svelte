<script lang="ts">
  // What a signed-in page shows before the account is known, on the server and in the first
  // paint: the page head's row (title and line) and a few panels, the sizes the real pages use
  // (PageHead, Section), so the shell is there from the first byte. It is the same for everyone;
  // `aria-busy` keeps the footer waiting (the root layout) and tells screen readers it is loading.
</script>

<div class="tool-sk" aria-busy="true" data-testid="tool-skeleton">
  <p class="sr-only" role="status">Loading your account…</p>
  <div class="head" aria-hidden="true">
    <span class="ui-skeleton title"></span>
    <span class="ui-skeleton line"></span>
  </div>
  <div class="blocks" aria-hidden="true">
    <span class="ui-skeleton block"></span>
    <span class="ui-skeleton block"></span>
    <span class="ui-skeleton block short"></span>
  </div>
</div>

<style>
  .tool-sk { min-width: 0; }
  /* PageHead: the title at --t-page / 1.25, a line at --t-ui / 1.5 eight below it, 24px after. */
  .head { display: grid; justify-items: start; margin-bottom: 24px; }
  .title { width: min(260px, 60%); height: calc(var(--t-page) * 1.25); border-radius: var(--radius); }
  .line { width: min(420px, 90%); height: calc(var(--t-ui) * 1.5); margin-top: 8px; border-radius: var(--radius); }
  .blocks { display: grid; gap: 16px; }
  .block { display: block; height: 120px; border-radius: var(--radius-card); border: 1px solid var(--border); }
  .short { height: 72px; }
</style>
