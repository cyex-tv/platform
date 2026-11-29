<script lang="ts">
  // The report form, shown in the overflow menu and in the review block. Signed out, it offers
  // sign-in instead; once sent, it says what happens next.
  import { tick } from 'svelte';
  import { page } from '$app/state';
  import { clean } from '$lib/format';
  import { unreachableMessage } from '../problem';
  import type { Viewer } from './viewer.svelte';

  let { viewer, name: raw, oncancel }: { viewer: Viewer; name: string; oncancel?: () => void } = $props();
  const name = $derived(clean(raw));
  let thanks = $state<HTMLElement>();

  const id = $props.id();
  let reason = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function send(e: SubmitEvent) {
    e.preventDefault();
    if (!reason.trim() || busy) return;
    busy = true;
    error = null;
    try {
      await viewer.report(reason.trim());
      await tick();
      thanks?.focus();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Couldn’t send the report. Try again.';
    } finally {
      busy = false;
    }
  }
</script>

<div class="report">
  <p class="sr-only" role="status">{viewer.reported ? 'Report sent.' : ''}</p>
  {#if viewer.reported}
    <p class="head" tabindex="-1" bind:this={thanks}>Report sent.</p>
    <p class="fine">A moderator will review this report and remove <bdi>{name}</bdi> if it breaks the guidelines.</p>
  {:else if viewer.who === 'out'}
    <p class="head">Sign in to report this emote.</p>
    <p class="fine">You need to be signed in so moderators can follow up if needed.</p>
    <a class="btn btn-s" href="/signin?back={encodeURIComponent(page.url.pathname)}">Sign in</a>
  {:else if viewer.who === 'none'}
    <p class="fine">{unreachableMessage()} Reports can’t be sent right now.</p>
  {:else}
    <form onsubmit={send}>
      <label class="head" for="{id}-reason">What’s wrong with <bdi>{name}</bdi>?</label>
      <textarea
        id="{id}-reason"
        aria-describedby="{id}-hint"
        class="input area"
        bind:value={reason}
        maxlength="500"
        rows="3"
        placeholder="Describe the issue, such as stolen art or hate speech…"
        disabled={viewer.who === 'loading'}
        {@attach (el) => el.focus({ preventScroll: true })}
      ></textarea>
      <p class="fine" id="{id}-hint">Moderators review every report. The creator won’t see who reported it.{#if !reason.trim()} Add a short description before sending.{/if}</p>
      <div class="row">
        <button class="btn btn-s" type="submit" disabled={busy || !reason.trim()}>{busy ? 'Sending…' : 'Send report'}</button>
        {#if oncancel}<button class="btn btn-s btn-ghost" type="button" onclick={oncancel}>Cancel</button>{/if}
      </div>
      {#if error}<p class="fine err" role="alert">{error}</p>{/if}
    </form>
  {/if}
</div>

<style>
  p { margin: 0; }
  .report { display: grid; gap: 8px; padding: 8px; }
  form { display: grid; gap: 8px; }
  .head:focus { outline: none; }
  .head { font-size: var(--t-ui); font-weight: 500; color: var(--text); }
  .area { height: auto; padding: 10px 12px; resize: vertical; line-height: 1.5; }
  .row { display: flex; gap: 8px; margin-top: 4px; }
  .err { color: var(--text); }
  .report > .btn { justify-self: start; margin-top: 4px; }
</style>
