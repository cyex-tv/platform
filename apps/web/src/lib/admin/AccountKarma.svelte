<script lang="ts">
  // An account's upload standing (karma, ADR 0041) as staff see it: the same figures as the
  // owner's Overview tile, and Reset (0 points, no streak; audited) for staff with
  // users.restrict or users.restrict_uploads. Reset asks once more on the button itself.
  import { gql } from '$lib/api';
  import State from '$lib/components/State.svelte';
  import type { KarmaFieldsFragment } from '$lib/gql/graphql';
  import KarmaStanding from '$lib/profile/KarmaStanding.svelte';
  import { ACCOUNT_KARMA, RESET_ACCOUNT_KARMA } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import Box from './ui/Box.svelte';

  // `resetHref` makes it a read-only summary (the Overview tab): no Reset, a link to where it lives.
  let { accountId, resetHref = null }: { accountId: string; resetHref?: string | null } = $props();
  const mayReset = $derived(!resetHref && (can('users.restrict') || can('users.restrict_uploads')));
  let karma = $state<KarmaFieldsFragment | null>(null);
  let problem = $state(false);
  let sure = $state(false);
  let busy = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_KARMA, { accountId })).accountKarma;
      if (mine === seq) karma = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    karma = null;
    sure = false;
    load();
  });

  async function reset() {
    if (!sure) {
      sure = true;
      return;
    }
    busy = true;
    try {
      karma = (await gql(RESET_ACCOUNT_KARMA, { accountId })).resetAccountKarma;
      notify('Upload standing reset.');
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
      sure = false;
    }
  }
</script>

<Box title="Upload standing" count={karma?.paused ? 'Paused' : karma?.instantApproval ? 'Instant approval' : null}>
  {#snippet actions()}
    {#if resetHref && (can('users.restrict') || can('users.restrict_uploads'))}<a class="ui-btn ghost small" href={resetHref} data-sveltekit-noscroll>Reset in Moderation</a>{/if}
    {#if mayReset && karma}
      <button class="ui-btn {sure ? 'danger' : 'ghost'} small" type="button" disabled={busy} onclick={reset} onblur={() => (sure = false)}>{sure ? 'Confirm reset' : 'Reset'}</button>
    {/if}
  {/snippet}
  {#if problem}
    <State bare kind="error" title="Couldn’t load the upload standing">
      {#snippet actions()}<button class="ui-btn secondary small" type="button" onclick={load}>Try again</button>{/snippet}
    </State>
  {:else if !karma}
    <State bare kind="loading" title="Loading standing…" />
  {:else}
    <KarmaStanding {karma} own={false} />
  {/if}
</Box>
