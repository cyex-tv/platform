<script lang="ts">
  // The way in: Continue with Twitch or Kick, coming back to `back`. Used by the sign-in pop-up and
  // the /signin page. The platform colours only on the small marks.
  import { signInUrl } from '$lib/api';

  let { back }: { back: string } = $props();
</script>

<div class="choices">
  <a class="choice" href={signInUrl('twitch', back)}>
    <span class="mark twitch" aria-hidden="true"
      ><svg viewBox="0 0 24 24" width="18" height="18"
        ><path d="M4.3 3 3 6.4v13.8h4.7V23h2.6l2.7-2.8h3.9L22 15V3H4.3Zm15.9 11.2-3 3h-4.7l-2.6 2.6v-2.6H5.9V4.8h14.3v9.4Zm-3-6.2v5.2h-1.8V8h1.8Zm-4.8 0v5.2h-1.8V8h1.8Z" /></svg
      ></span
    >
    <span class="nm">Continue with Twitch</span>
  </a>
  <a class="choice" href={signInUrl('kick', back)}>
    <span class="mark kick" aria-hidden="true"
      ><svg viewBox="0 0 24 24" width="18" height="18"><path d="M3 3h6v4h2V5h2V3h8v6h-2v2h-2v2h2v2h2v6h-8v-2h-2v-2H9v4H3V3Z" /></svg></span
    >
    <span class="nm">Continue with Kick</span>
  </a>
</div>

<style>
  .choices { display: grid; gap: 10px; }
  .choice { display: flex; align-items: center; justify-content: center; gap: 10px; height: 48px; padding: 0 16px;
    border: 1px solid var(--border-strong); border-radius: var(--radius-btn); background: var(--surface); color: var(--text);
    font-size: var(--t-ui); font-weight: 600; text-decoration: none;
    transition: background-color var(--fast), border-color var(--fast), transform var(--dur-press) ease-out; }
  .choice:active { transform: scale(var(--press)); }
  .mark { display: inline-grid; place-items: center; flex: none; width: 24px; height: 24px; border-radius: var(--radius-sm, 3px); }
  .mark svg { display: block; }
  .twitch { color: var(--twitch); }
  .kick { color: var(--kick); background: #0b0e0f; }
  .mark path { fill: currentColor; }
  @media (hover: hover) and (pointer: fine) { .choice:hover { background: var(--surface-2); border-color: var(--muted); } }
  @media (forced-colors: active) { .mark { forced-color-adjust: auto; } }
</style>
