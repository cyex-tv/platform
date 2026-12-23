<script lang="ts">
  // The two staff actions on an account's offline screen (ADR 0093), as one dialog for the Offline screens
  // page and the account's Moderation tab. Remove (offline_screens.remove): a reason the account is told, and
  // optionally a stop on uploading in the same go. Stop uploads (offline_screens.restrict): until a day or for
  // good, with a reason for staff; it says when a stop is running already, which can be lifted here.
  //   <OfflineScreenActions bind:this={actions} ondone={reload} />   actions.remove(target)   actions.stop(target)
  import { gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import { dateTime, toLocalInput } from '$lib/format';
  import type { AdminOfflineScreenFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT_OFFLINE_SCREEN, LIFT_OFFLINE_SCREEN_RESTRICTION, REMOVE_ACCOUNT_OFFLINE_SCREEN, RESTRICT_OFFLINE_SCREEN_UPLOADS } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { DURATIONS, endFor, type Duration } from './restrictions';
  const uid = $props.id();

  /** `id`: the screen to remove; null is the one the account has set. */
  export type Target = { accountId: string; name: string; id: string | null };
  let { ondone }: { ondone: () => void | Promise<void> } = $props();
  const mayRestrict = can('offline_screens.restrict');

  let dialog: Dialog;
  let mode = $state<'remove' | 'stop'>('remove');
  let target = $state<Target | null>(null);
  let length = $state<Duration>('7d');
  let custom = $state('');
  let minLocal = $state('');
  let reason = $state('');
  let also = $state(false);
  let error = $state('');
  let busy = $state(false);
  let running = $state<AdminOfflineScreenFieldsFragment['restriction'] | null>(null);
  let look = $state<'loading' | 'done' | 'failed'>('loading');
  let seq = 0;

  const stops = $derived(mode === 'stop' || also);

  function open(m: 'remove' | 'stop', t: Target) {
    mode = m;
    target = t;
    length = '7d';
    const now = new Date();
    minLocal = toLocalInput(new Date(now.getTime() + 60_000));
    custom = toLocalInput(new Date(now.getTime() + 14 * 24 * 3_600_000));
    reason = '';
    also = false;
    error = '';
    running = null;
    dialog.open();
    if (m === 'stop') void check(t.accountId);
  }
  export const remove = (t: Target) => open('remove', t);
  export const stop = (t: Target) => open('stop', t);

  async function check(accountId: string) {
    const mine = ++seq;
    look = 'loading';
    try {
      const r = (await gql(ACCOUNT_OFFLINE_SCREEN, { accountId })).accountOfflineScreen;
      if (mine !== seq) return;
      running = r.restriction ?? null;
      look = 'done';
    } catch {
      if (mine === seq) look = 'failed';
    }
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const t = target;
    if (busy || !t) return;
    error = '';
    const why = reason.trim();
    if (!why) {
      error = 'Enter a reason.';
      return;
    }
    let until: string | null = null;
    if (stops) {
      try {
        until = endFor(length, new Date(), custom);
      } catch (err) {
        error = (err as Error).message;
        return;
      }
    }
    const stopped = () => (until ? `until ${dateTime(until)}` : 'permanently');
    busy = true;
    try {
      if (mode === 'remove') {
        await gql(REMOVE_ACCOUNT_OFFLINE_SCREEN, { accountId: t.accountId, id: t.id, reason: why });
        // Removed for sure from here on: a stop that fails is said on its own, and the list still updates.
        if (also) {
          try {
            await gql(RESTRICT_OFFLINE_SCREEN_UPLOADS, { accountId: t.accountId, reason: why, until, removeCurrent: false });
            notify(`Offline screen removed, and uploads stopped ${stopped()}.`);
          } catch {
            notify('Offline screen removed, but uploads weren’t stopped. Try that again.', true);
          }
        } else notify('Offline screen removed. The account was told.');
      } else {
        await gql(RESTRICT_OFFLINE_SCREEN_UPLOADS, { accountId: t.accountId, reason: why, until, removeCurrent: false });
        notify(`Offline screen uploads stopped ${stopped()}.`);
      }
      dialog.close();
      await ondone();
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }

  async function lift() {
    const t = target;
    if (busy || !t) return;
    busy = true;
    try {
      await gql(LIFT_OFFLINE_SCREEN_RESTRICTION, { accountId: t.accountId });
      notify('Offline screen uploads allowed again.');
      dialog.close();
      await ondone();
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} titleId="{uid}-title" {busy} guard={!!reason.trim()} onsubmit={submit}>
  {#snippet heading()}{mode === 'remove' ? 'Remove offline screen' : 'Stop offline screen uploads'}{/snippet}
  {#if mode === 'remove'}
    <p class="ui-hint intro">Viewers see the usual offline page instead. The file is deleted for everyone who uploaded it and can’t be uploaded again.</p>
  {:else}
    <p class="ui-hint intro">Stops <bdi>{target?.name}</bdi> uploading offline screens. The ones they have stay: remove them separately.</p>
    <!-- Two lines and a button, kept free while it is looked up. -->
    <div class="now" role="status">
      <span class="words">
        {#if look === 'loading'}Checking for a running stop…
        {:else if look === 'failed'}Couldn’t check for a running stop.
        {:else if running}<strong>Stopped {running.until ? `until ${dateTime(running.until)}` : 'permanently'}</strong><span class="why" title={running.reason}>{running.reason}</span>
        {:else}No stop is running.{/if}
      </span>
      {#if running}<button class="ui-btn secondary small" type="button" disabled={busy} onclick={lift}>Lift</button>{/if}
    </div>
  {/if}
  <label class="ui-field">
    <span class="ui-label">Reason</span>
    <textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} aria-describedby="{uid}-hint"></textarea>
    <span class="ui-hint" id="{uid}-hint">{mode === 'remove' ? 'They see this reason in their notification.' : 'Visible to staff only.'}</span>
  </label>
  {#if mode === 'stop' || mayRestrict}
    {#if mode === 'remove'}<label class="ui-check also"><input type="checkbox" bind:checked={also} /> <span>Also stop uploads</span></label>{/if}
    <!-- Both fields are always there, only off until they apply: the dialog keeps its size. -->
    <div class="len">
      <label class="ui-field">
        <span class="ui-label">Duration</span>
        <select class="ui-input" bind:value={length} disabled={!stops}>
          {#each DURATIONS as d (d.value)}<option value={d.value}>{d.label}</option>{/each}
        </select>
      </label>
      <div class="ui-field" class:off={!stops || length !== 'custom'}>
        <label class="ui-label" for="{uid}-ends">Ends</label>
        <DateInput id="{uid}-ends" class="ui-input" type="datetime-local" bind:value={custom} min={minLocal} tabindex={stops && length === 'custom' ? 0 : -1} />
      </div>
    </div>
  {/if}
  <p class="ui-error err" role="alert">{error}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn {mode === 'remove' ? 'danger' : 'primary'}" type="submit" disabled={busy}>{mode === 'remove' ? 'Remove' : 'Stop uploads'}</button>
  {/snippet}
</Dialog>

<style>
  .intro { margin: 0 0 12px; }
  .now { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 12px; height: 56px; margin: 0 0 12px; padding: 0 12px; border: 1px solid var(--border);
    border-radius: var(--radius); font-size: var(--t-small); color: var(--muted); }
  .words { display: grid; gap: 1px; min-width: 0; }
  .words strong { font-weight: 600; color: var(--text); }
  .why { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .also { margin: 0 0 8px; }
  .len { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr); gap: 12px; }
  .off { visibility: hidden; }
  /* The line is always there, so a message appearing moves nothing. */
  .err { margin: 0; min-height: 1.4em; line-height: 1.4; }
  textarea { resize: vertical; min-height: 72px; width: 100%; }
</style>
