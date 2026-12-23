<script lang="ts">
  // Your API token (ADR 0028, 0029): when the live one expires, and a button that makes a new one
  // and shows it here, with Copy. The API keeps only its hash, so a token is shown once, right
  // after it is made; it lasts 3 days and rotates whenever a session signs out, one or all.
  // Nothing here stores it: it lives in this component until the page goes. Below it, the tokens
  // staff made for you (ADR 0091).
  import { ApiError, gql } from '$lib/api';
  import { useCopied } from '$lib/clipboard.svelte';
  import { serverMessage } from '$lib/components/problem';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import { MY_CONSOLE_TOKEN, REVOKE_SESSION } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { Gate } from '$lib/tool/gate.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { expiryText, makeToken } from './console-token';
  import IssuedTokens from './IssuedTokens.svelte';

  // A short rest after each: the API makes five an hour, a double click mustn't burn two.
  const gate = new Gate(1500);
  const copied = useCopied();
  let expiresAt = $state<string | null>(null);
  let id = $state('');
  let token = $state('');
  let revoking = $state(false);
  let problem = $state('');

  $effect(() => {
    let live = true;
    gql(MY_CONSOLE_TOKEN, {})
      .then((d) => {
        if (!live || token) return;
        id = d?.myConsoleToken?.id ?? '';
        expiresAt = d?.myConsoleToken?.expiresAt ?? null;
      })
      .catch(() => {});
    return () => (live = false);
  });

  const make = () =>
    gate.run(async () => {
      problem = '';
      try {
        const made = await makeToken();
        token = made.token;
        id = made.sessionId;
        expiresAt = made.expiresAt || null;
        copied.reset();
      } catch (err) {
        problem = err instanceof ApiError ? err.message : serverMessage();
      }
    });

  async function revoke() {
    revoking = true;
    try {
      await gql(REVOKE_SESSION, { id });
      id = token = '';
      expiresAt = null;
      notify('API token revoked. It’s no longer valid.');
    } catch (err) {
      fail(err);
    } finally {
      revoking = false;
    }
  }

  const expiry = $derived(expiryText(expiresAt));
</script>

<Section title="API token" id="token-h" lead="A personal Bearer token that acts as your account in the API. One at a time, valid for 3 days, and invalidated when you sign out of any session.">
  <Row label="Current token" hint={expiry ? `Expires ${expiry}` : 'None'}>
    {#if id}<Confirm label="Revoke" confirm="Click again to revoke" busy={revoking} onconfirm={revoke} />{/if}
    <button class="ui-btn secondary" type="button" disabled={gate.busy || revoking} onclick={make}>{expiresAt ? 'New token' : 'Create token'}</button>
  </Row>
  {#if token}
    <div class="tok">
      <input class="ui-input ui-mono" type="text" readonly aria-label="API token" value={token} onfocus={(e) => e.currentTarget.select()} />
      <button class="ui-btn secondary" type="button" onclick={() => copied.copy(token)}>{copied.copied ? 'Copied' : copied.failed ? 'Copy failed' : 'Copy'}</button>
    </div>
  {/if}
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <IssuedTokens />
</Section>

<style>
  .tok { display: flex; gap: 8px; align-items: center; padding: 10px 0; border-bottom: 1px solid var(--border); min-width: 0; }
  .tok input { flex: 1 1 auto; min-width: 0; }
  .problem { margin: 8px 0 0; font-size: var(--t-small); color: var(--muted); }
</style>
