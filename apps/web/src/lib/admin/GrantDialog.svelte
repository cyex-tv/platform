<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  // Give an account a badge or paint, with an optional reason for the audit log (cosmetics.grant).
  // Either the cosmetic is fixed (from its admin row) and you search for the account by name or by
  // any Twitch or Kick login (the site's account picker), or the account is fixed (admin Users)
  // and you pick from what it doesn't own yet.
  import { gql } from '$lib/api';
  import type { CosmeticKind } from '$lib/gql/graphql';
  import { iso } from '$lib/format';
  import { GRANT_COSMETIC } from '$lib/queries';
  import { pastedAccount } from './people';
  import { who } from './names.svelte';
  import { notify } from '$lib/tool/notices.svelte';

  type Choice = { id: string; name: string };
  type Props = {
    kind: CosmeticKind;
    /** The cosmetic to give; or leave it out and pass `choices`. */
    cosmetic?: Choice;
    choices?: Choice[];
    /** The account to give it to; or leave it out to search for one. */
    account?: { id: string; displayName: string };
    ongranted?: () => void;
  };
  let { kind, cosmetic, choices = [], account, ongranted }: Props = $props();

  let dialog: Dialog;
  // The account picked in the search: its id, and its name when the search gave it.
  let target = $state('');
  let targetName = $state('');
  let pick = $state('');
  let reason = $state('');
  let busy = $state(false);
  let problem = $state('');
  const noun = $derived(kind === 'BADGE' ? 'badge' : 'paint');

  // The cosmetic for this opening (a list's row), else the `cosmetic` prop.
  let chosen = $state<Choice | undefined>();
  const fixed = $derived(chosen ?? cosmetic);

  export function open(what?: Choice) {
    chosen = what;
    target = '';
    targetName = '';
    reason = '';
    problem = '';
    pick = choices[0]?.id ?? '';
    dialog.open();
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    problem = '';
    const what = fixed ?? choices.find((c) => c.id === pick);
    if (!what) return void (problem = `Select a ${noun}.`);
    const to = account ? account.id : target;
    if (!to) return void (problem = 'Search for an account.');
    busy = true;
    try {
      const text = reason.trim();
      await gql(GRANT_COSMETIC, { input: { accountId: to, kind, cosmeticId: what.id, reason: text || null } });
      dialog.close();
      const name = account?.displayName ?? (targetName || who(to)?.name || 'the account');
      notify(`Granted ${iso(what.name)} to ${iso(name)}.`);
      ongranted?.();
    } catch (err) {
      problem = err instanceof Error ? err.message : 'Couldn’t grant cosmetic. Try again.';
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} title="Grant {fixed ? iso(fixed.name) : `a ${noun}`}{account ? ` to ${iso(account.displayName)}` : ''}" titleId="grant-title" {busy} guard={!!(target || reason.trim())} onsubmit={submit}>
  <div>
    {#if !account}
      <div class="adm-lv">
        <span class="l">Account</span>
        <div class="v who">
          <UserFilter label="Account" hideLabel placeholder="Find an account…" width="100%" value={target} ids={pastedAccount}
            onchange={(id: string, p: Person | null) => { target = id; targetName = p?.account.displayName ?? ''; }} />
        </div>
      </div>
    {/if}
    {#if !fixed}
      <label class="adm-lv">
        <span class="l">{kind === 'BADGE' ? 'Badge' : 'Paint'}</span>
        <span class="v">
          {#if choices.length}
            <select class="ui-input" bind:value={pick}>
              {#each choices as c (c.id)}<option value={c.id}>{iso(c.name)}</option>{/each}
            </select>
          {:else}
            <span class="ui-hint">They own every {noun} already.</span>
          {/if}
        </span>
      </label>
    {/if}
    <label class="adm-lv top">
      <span class="l">Reason<small>Optional, kept in the audit log</small></span>
      <span class="v"><textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} placeholder="Why they get it"></textarea></span>
    </label>
  </div>
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy || (!fixed && !choices.length)}>{busy ? 'Granting…' : 'Grant'}</button>
  {/snippet}
</Dialog>

<style>
  .who { min-width: 0; }
  .adm-lv .v .ui-input { flex: 1 1 180px; min-width: 0; }
  .adm-lv.top { align-items: start; }
  textarea { resize: vertical; min-height: 72px; }
</style>
