<script lang="ts">
  // The written logo: "cyex" with a small "tv" raised at its top right, like a trademark sign.
  // It reads and copies as "cyex.tv" (the dot is there, only hidden). Size and weight come from
  // the parent's font, so the header and the footer each set their own.
</script>

<span class="wm">cyex<span class="sr-only">.</span><span class="tv">tv</span></span>

<style>
  .wm { display: inline-flex; align-items: flex-start; line-height: 1; white-space: nowrap; }
  /* In the accent, like the mark's lit middle bar beside it, and level with the top of the letters. */
  .tv { margin: -.04em 0 0 .05em; font-size: .62em; font-weight: 700; letter-spacing: 0; line-height: 1; color: var(--accent-text); }
</style>
