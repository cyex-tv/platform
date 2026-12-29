<script lang="ts">
  // The one loading and error state inside a section (an admin Box, an inspector block, a panel in
  // Settings): a single quiet row the height of a list row, so the section doesn't jump when its rows arrive. A whole
  // page uses LoadGate; an empty list says so in its own words (`.box-none`).
  //   {#if problem || !rows}<PanelState {problem} what="sessions" onretry={load} />{:else}…{/if}
  type Props = {
    /** Truthy: loading failed (a string is shown as the reason). Falsy, an empty string included (several panels keep their error as '' until one happens): still loading. Loading is not announced (a page holds several panels): the spinner is visual and the error is an alert. */
    problem?: string | boolean | null;
    /** What is loading, lowercase: "sessions", "audit log". */
    what: string;
    onretry?: () => void;
  };
  let { problem = null, what, onretry }: Props = $props();
</script>

{#if problem}
  <div class="ps err" role="alert">
    <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 8v5M12 16.5v.01" /></svg>
    <span class="t">Couldn’t load {what}{#if typeof problem === 'string'}<span class="why">{problem}</span>{/if}</span>
    {#if onretry}<button class="ui-btn secondary small" type="button" onclick={onretry}>Try again</button>{/if}
  </div>
{:else}
  <p class="ps" aria-busy="true"><span class="ui-spinner" aria-hidden="true"></span><span class="t">Loading {what}…</span></p>
{/if}

<style>
  .ps { display: flex; align-items: center; gap: 10px; min-height: 44px; margin: 0; padding: 6px 0; font-size: var(--t-small); color: var(--muted); }
  .ps .ui-spinner { flex: none; width: 14px; height: 14px; }
  .err { flex-wrap: wrap; color: var(--text); }
  .err svg { flex: none; fill: none; stroke: var(--red); stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  .t { flex: 1 1 160px; min-width: 0; overflow-wrap: anywhere; }
  .why { display: block; font-size: var(--t-fine); color: var(--muted); }
</style>
