<script lang="ts">
  // The way in, for the sign-in pop-up and the /signin page: the mark and the heading, Continue with
  // Twitch or Kick (coming back to `back`; the platform colours only on the small marks), then how
  // to add the other platform to an account you already have (so nobody makes a second one by
  // mistake), and the terms and privacy policy that signing in agrees to.
  import { signInUrl } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';

  type Props = { back: string; /** The page's h1, or the pop-up's h2. */ page?: boolean; titleId: string };
  let { back, page = false, titleId }: Props = $props();
</script>

<div class="signin">
  <header class="top">
    <Mark size={40} />
    <svelte:element this={page ? 'h1' : 'h2'} id={titleId} class="title">Sign in to cyex.tv</svelte:element>
  </header>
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
  <aside class="link">
    <Icon name="link" size={16} />
    <p>
      <strong>Have an account on the other platform?</strong>
      Sign in with that one, then connect this one in <a href="/me/account">account settings</a>. That way you keep one account.
    </p>
  </aside>
  <p class="legal">By continuing, you agree to the <a href="/terms">Terms</a> and <a href="/privacy">Privacy Policy</a>.</p>
</div>

<style>
  .signin { display: grid; gap: 24px; }
  .top { display: grid; justify-items: center; gap: 14px; text-align: center; }
  .title { margin: 0; font-size: 1.5rem; line-height: 1.2; font-weight: 700; letter-spacing: -.015em; text-wrap: balance; }
  .choices { display: grid; gap: 10px; }
  /* The note on linking: a quiet panel with the link icon, its question in the text colour. */
  .link { display: grid; grid-template-columns: auto 1fr; align-items: start; gap: 10px; padding: 12px 14px; border: 1px solid var(--border);
    border-radius: var(--radius-btn); background: var(--surface); color: var(--muted); }
  .link :global(.icon) { margin-top: 2px; color: var(--dim); }
  .link p { margin: 0; font-size: var(--t-fine); line-height: 1.5; text-wrap: pretty; }
  .link strong { display: block; margin-bottom: 2px; font-weight: 600; color: var(--text); }
  /* The terms: one centred line under a hairline, the smallest text in the pop-up. */
  .legal { margin: 0; padding-top: 16px; border-top: 1px solid var(--border); font-size: var(--t-fine); line-height: 1.5;
    text-align: center; color: var(--dim); text-wrap: balance; }
  a:not(.choice) { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px;
    transition: text-decoration-color var(--fast); }
  a:not(.choice):active { opacity: .6; transition: none; }
  @media (hover: hover) and (pointer: fine) { a:not(.choice):hover { text-decoration-color: currentColor; } }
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
