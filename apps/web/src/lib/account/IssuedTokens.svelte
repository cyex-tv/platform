<script lang="ts">
  // The API tokens staff made for you (ADR 0091), under your own in Settings → Account; nothing
  // when there are none, and an error when they couldn't be read. Each row says when it ends, or that it doesn't, and has Revoke. A new one
  // has Show token, which works once: the API keeps only its hash from then on.
  import { onMount } from 'svelte';
  import PanelState from '$lib/admin/ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import { useCopied } from '$lib/clipboard.svelte';
  import { serverMessage } from '$lib/components/problem';
  import Row from '$lib/components/Row.svelte';
  import { iso } from '$lib/format';
  import type { IssuedTokenFieldsFragment } from '$lib/gql/graphql';
  import { MY_ISSUED_TOKENS, REVEAL_ISSUED_TOKEN, REVOKE_ISSUED_TOKEN } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { tokenHint } from './issued-tokens';

  const copied = useCopied();
  let tokens = $state<IssuedTokenFieldsFragment[]>([]);
  let shown = $state<{ id: string; token: string } | null>(null);
  let busy = $state<string | null>(null);
  let unread = $state('');

  async function load() {
    unread = '';
    try {
      tokens = (await gql(MY_ISSUED_TOKENS, {})).myIssuedTokens ?? [];
    } catch (err) {
      unread = err instanceof Error ? err.message : serverMessage();
    }
  }
  onMount(load);

  async function show(id: string) {
    if (busy) return;
    busy = id;
    try {
      const r = (await gql(REVEAL_ISSUED_TOKEN, { id })).revealIssuedToken;
      tokens = tokens.map((t) => (t.id === id ? r.issuedToken : t));
      shown = { id, token: r.token };
      copied.reset();
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
    }
  }

  async function revoke(t: IssuedTokenFieldsFragment) {
    busy = t.id;
    try {
      await gql(REVOKE_ISSUED_TOKEN, { id: t.id });
      tokens = tokens.filter((x) => x.id !== t.id);
      if (shown?.id === t.id) shown = null;
      notify(`Revoked ${iso(t.name)}. It’s no longer valid.`);
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
    }
  }
</script>

{#if unread}
  <PanelState problem={unread} what="tokens from staff" onretry={load} />
{:else if tokens.length}
  <h3>From staff</h3>
  <p class="lead">Tokens staff created for you. They act as your account and stay active when you sign out. Each one is shown once; if you lose it, revoke it and ask for a new one.</p>
  {#each tokens as t (t.id)}
    <Row label={t.name} truncate hint={tokenHint(t)}>
      {#if !t.revealedAt && !t.expired}
        <button class="ui-btn secondary" type="button" disabled={busy !== null} onclick={() => show(t.id)}>Show token</button>
      {/if}
      <Confirm label="Revoke" name={t.name} confirm="Click again to revoke" busy={busy === t.id} onconfirm={() => revoke(t)} />
    </Row>
    {#if shown?.id === t.id}
      {@const value = shown.token}
      <div class="made" role="status">
        <p>Copy the token now; it won’t be shown again.</p>
        <div class="tok">
          <input class="ui-input ui-mono" type="text" readonly aria-label="Token {t.name}" {value} onfocus={(e) => e.currentTarget.select()} />
          <button class="ui-btn secondary" type="button" onclick={() => copied.copy(value)}>{copied.copied ? 'Copied' : copied.failed ? 'Copy failed' : 'Copy'}</button>
          <button class="ui-btn ghost" type="button" onclick={() => (shown = null)}>Done</button>
        </div>
      </div>
    {/if}
  {/each}
{/if}

<style>
  h3 { margin: 20px 0 0; font-size: var(--t-ui); font-weight: 600; }
  .lead { max-width: 72ch; margin: 4px 0 0; font-size: var(--t-small); line-height: 1.45; color: var(--muted); }
  .made { padding: 10px 0; border-bottom: 1px solid var(--border); }
  .made p { margin: 0 0 8px; font-size: var(--t-small); }
  .tok { display: flex; gap: 8px; align-items: center; min-width: 0; }
  .tok input { flex: 1 1 auto; min-width: 0; }
  @media (max-width: 639.98px) { .tok input { font-size: 16px; } }
</style>
