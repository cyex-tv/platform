<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  // Make a set for an account: yours, or one you edit with SETS. Opens its page when made, ready to add emotes.
  //   <NewSetDialog bind:this={dlg} ownerId={id} mine hasPersonal={false} oncreated={…} />  dlg.open()
  import { goto } from '$app/navigation';
  import { ApiError, gql } from '$lib/api';
  import type { SetKind } from '$lib/gql/graphql';
  import { CREATE_SET } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { target as store } from '$lib/components/browse/target.svelte';
  import { forgetProfile } from './data.svelte';
  import LimitNote from '$lib/components/LimitNote.svelte';

  type Props = { ownerId: string; mine: boolean; hasPersonal: boolean };
  let { ownerId, mine, hasPersonal }: Props = $props();

  let dialog: Dialog;
  let name = $state('');
  let kind = $state<SetKind>('CHANNEL');
  let failure = $state('');
  let creating = $state(false);
  let tried = $state(false);
  const nameError = $derived(tried && !name.trim() ? 'Enter a name.' : failure || null);

  function pickKind(k: SetKind) {
    kind = k;
  }

  export function open() {
    name = '';
    tried = false;
    kind = 'CHANNEL';
    failure = '';
    dialog.open();
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (creating) return;
    tried = true;
    failure = '';
    const trimmed = name.trim();
    if (!trimmed) return;
    creating = true;
    try {
      const r = await gql(CREATE_SET, { input: { name: trimmed, kind, ownerId: mine ? null : ownerId } });
      dialog.close();
      forgetProfile('library:');
      if (store.sets) void store.refresh();
      notify(`${trimmed} created.`);
      await goto(`/sets/${r.createSet.id}?tab=add`);
    } catch (err) {
      // In the dialog, where it is seen (a toast would sit behind it).
      failure = err instanceof ApiError && err.message ? err.message : 'Couldn’t create the set. Try again.';
    } finally {
      creating = false;
    }
  }
</script>

<Dialog bind:this={dialog} title="New set" titleId="new-set-title" guard={!!name.trim()} onsubmit={create}>
  <label class="ui-field">
    <span class="ui-label">Name</span>
    <input class="ui-input" bind:value={name} maxlength="100" placeholder="Main" aria-invalid={nameError ? 'true' : undefined} aria-describedby={nameError ? 'new-set-err' : undefined} />
    {#if nameError}<span class="ui-error" id="new-set-err" role="alert">{nameError}</span>{:else}<LimitNote value={name} max={100} />{/if}
  </label>
  <div class="ui-field">
    <span class="ui-label" id="kind-label">Type</span>
    <Segmented label="Type" options={[{ value: 'CHANNEL', label: 'Channel', icon: 'tv' }, { value: 'PERSONAL', label: 'Personal', icon: 'user', disabled: hasPersonal }]} value={kind} onchange={pickKind} />
    <span class="ui-hint">
      {#if hasPersonal}{mine ? 'You have' : 'This account has'} a personal set already; there’s one per account.{:else if kind === 'PERSONAL'}Approved emotes only, shown wherever {mine ? 'you chat' : 'they chat'}.{:else}For a channel’s chat. Pick it as the active set in Channels.{/if}
    </span>
  </div>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={creating}>{creating ? 'Creating…' : 'Create'}</button>
  {/snippet}
</Dialog>
