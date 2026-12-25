<script lang="ts">
  // The API tokens staff made for an account (ADR 0091; users.api_tokens or a finer one): what each is for, when
  // it ends and was last used, Revoke, and a dialog that makes another. The token itself never
  // comes here: its owner shows it once in Settings → Account.
  import PanelState from './ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { endOf, endText, useText } from '$lib/account/issued-tokens';
  import type { AccountIssuedTokensQuery } from '$lib/gql/graphql';
  import { ACCOUNT_ISSUED_TOKENS, CREATE_ISSUED_TOKEN, DELETE_ISSUED_TOKEN } from '$lib/queries';
  import { count, date, iso, toLocalInput } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import AccountLink from './AccountLink.svelte';
  import Box from './ui/Box.svelte';
  import { canAny } from '$lib/tool/can-any';

  type Row = AccountIssuedTokensQuery['accountIssuedTokens'][number];
  type End = 'date' | 'never';
  let { accountId, refresh = '' }: { accountId: string; refresh?: string } = $props();
  const uid = $props.id();
  const mayCreate = $derived(canAny('users.api_tokens', 'users.api_tokens_create'));
  const mayRevoke = $derived(canAny('users.api_tokens', 'users.api_tokens_revoke'));
  let rows = $state<Row[] | null>(null);
  let problem = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_ISSUED_TOKENS, { accountId })).accountIssuedTokens;
      if (mine === seq) rows = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    void refresh;
    load();
  });

  let dialog: Dialog;
  let name = $state('');
  let end = $state<End>('date');
  let ends = $state('');
  let min = $state('');
  let error = $state('');
  let busy = $state(false);
  let revoking = $state<string | null>(null);

  function open() {
    const now = Date.now();
    name = '';
    end = 'date';
    min = toLocalInput(new Date(now + 60_000));
    ends = toLocalInput(new Date(now + 90 * 86_400_000));
    error = '';
    dialog.open();
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = '';
    if (!name.trim()) {
      error = 'Enter a name, such as the bot using it.';
      return;
    }
    let expiresAt: string | null;
    try {
      expiresAt = endOf(end === 'never', ends);
    } catch (err) {
      error = (err as Error).message;
      return;
    }
    busy = true;
    try {
      const made = (await gql(CREATE_ISSUED_TOKEN, { accountId, input: { name: name.trim(), expiresAt } })).createIssuedToken;
      rows = [...(rows ?? []), made];
      notify('Token created. The user can show it in their account settings.');
      dialog.close();
    } catch (err) {
      error = (err as Error).message;
    } finally {
      busy = false;
    }
  }

  async function revoke(t: Row) {
    revoking = t.id;
    try {
      await gql(DELETE_ISSUED_TOKEN, { id: t.id });
      rows = (rows ?? []).filter((x) => x.id !== t.id);
      notify(`Revoked ${iso(t.name)}.`);
    } catch (err) {
      fail(err);
    } finally {
      revoking = null;
    }
  }
</script>

<Box title="API tokens" count={rows ? count(rows.length) : null}>
  {#if problem || !rows}
    <PanelState {problem} what="API tokens" onretry={load} />
  {:else}
    {#if rows.length === 0}
      <p class="box-none">No staff-made tokens.</p>
    {:else}
      <table class="adm-table stack">
        <thead><tr><th>Name</th><th>Expiry</th><th>Use</th><th>Created</th><th><span class="sr">Actions</span></th></tr></thead>
        <tbody>
          {#each rows as t (t.id)}
            <tr>
              <td class="pk lead" title={t.name}><strong>{t.name}</strong></td>
              <td data-l="Expiry">{endText(t)}</td>
              <td data-l="Use">{useText(t)}</td>
              <td data-l="Created"><span>{date(t.createdAt)}{#if t.createdById}{' '}by <AccountLink id={t.createdById} />{/if}</span></td>
              <td class="act">{#if mayRevoke}<Confirm label="Revoke" name={t.name} small confirm="Click again to revoke" busy={revoking === t.id} onconfirm={() => revoke(t)} />{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
    {#if mayCreate}<div class="new"><button class="ui-btn secondary small" type="button" onclick={open}>Create token</button></div>{/if}
  {/if}
</Box>

<Dialog bind:this={dialog} titleId="{uid}-title" {busy} guard={!!name.trim()} onsubmit={create}>
  {#snippet heading()}Create an API token{/snippet}
  <p class="note">It acts as this user, without staff permissions. Only they can see it, once, in their account settings.</p>
  <label class="ui-field">
    <span class="ui-label">Name</span>
    <input class="ui-input" type="text" maxlength="64" placeholder="What it’s for, such as a bot" bind:value={name} />
  </label>
  <div class="ui-field">
    <span class="ui-label" aria-hidden="true">Expiry</span>
    <Segmented label="Expiry" size="s" options={[{ value: 'date', label: 'On a date' }, { value: 'never', label: 'Never' }]} value={end} onchange={(v) => (end = v as End)} />
  </div>
  {#if end === 'date'}
    <div class="ui-field">
      <label class="ui-label" for="{uid}-ends">Expires</label>
      <DateInput id="{uid}-ends" class="ui-input" type="datetime-local" bind:value={ends} {min} />
    </div>
  {/if}
  {#if error}<p class="ui-error" role="alert">{error}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>Create token</button>
  {/snippet}
</Dialog>

<style>
  td strong { font-size: var(--t-small); }
  .adm-table { border-top: 0; }
  .act { text-align: right; }
  .new { padding-top: 10px; }
  .note { margin: 0; font-size: var(--t-small); color: var(--muted); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  @media (max-width: 639.98px) { .act { text-align: left; } }
</style>
