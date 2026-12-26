<script lang="ts">
  // Revokes a developer app (revokeDeveloperApp, apps.revoke, ADR 0100): what it does, and a reason
  // that is optional and goes to the app's owner.
  import { gql } from '$lib/api';
  import { serverMessage } from '$lib/components/problem';
  import Dialog from '$lib/components/Dialog.svelte';
  import { count } from '$lib/format';
  import { REVOKE_DEVELOPER_APP } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import type { StaffApp } from './developer-apps';

  let { onrevoked }: { onrevoked: (app: StaffApp) => void } = $props();
  const uid = $props.id();
  let dialog: Dialog;
  let app = $state<StaffApp | null>(null);
  let reason = $state('');
  let error = $state('');
  let busy = $state(false);

  export function open(of: StaffApp) {
    app = of;
    reason = '';
    error = '';
    dialog.open();
  }

  async function revoke(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !app) return;
    busy = true;
    error = '';
    try {
      const r = (await gql(REVOKE_DEVELOPER_APP, { id: app.id, reason: reason.trim() || null })).revokeDeveloperApp as StaffApp;
      notify(`Revoked ${r.name}.`);
      dialog.close();
      onrevoked(r);
    } catch (err) {
      error = err instanceof Error && err.message ? err.message : serverMessage();
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} class="revoke-app" titleId="{uid}-t" {busy} guard={!!reason.trim()} onsubmit={revoke}>
  {#snippet heading()}Revoke app{/snippet}
  <p class="lead">
    <b><bdi>{app?.name}</bdi></b> stops working at once.
    {#if app?.users}{count(app.users)} {app.users === 1 ? 'person is' : 'people are'} signed out of it, and nobody{:else}Nobody{/if} can sign in with it until staff restore it. Its owner is told and can’t undo it.
  </p>
  <label class="ui-field">
    <span class="ui-label">Reason (optional)</span>
    <textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} aria-describedby="{uid}-r"></textarea>
    <span class="ui-hint" id="{uid}-r">The app’s owner sees it.</span>
  </label>
  <p class="ui-error err" role="alert">{error}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn danger" type="submit" disabled={busy}>Revoke app</button>
  {/snippet}
</Dialog>

<style>
  .lead { margin: 0 0 12px; font-size: var(--t-small); line-height: 1.5; color: var(--muted); overflow-wrap: anywhere; }
  .lead b { color: var(--text); font-weight: 600; }
  textarea { resize: vertical; min-height: 72px; width: 100%; }
  /* The line is always there, so a message appearing moves nothing. */
  .err { margin: 0; min-height: 1.4em; line-height: 1.4; }
</style>
