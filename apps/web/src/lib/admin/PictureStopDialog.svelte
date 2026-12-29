<script lang="ts">
  // Stop an account uploading profile pictures from a picture report (avatars.restrict): a length
  // and a reason, as the stop on the account's own page (AccountAvatar). It doesn't touch the
  // picture or the report: remove or dismiss those separately. Replaces a stop that is running.
  import { gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { dateTime, toLocalInput } from '$lib/format';
  import { RESTRICT_AVATAR_UPLOADS } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { DURATIONS, endFor, type Duration } from './restrictions';
  const dateId = $props.id();

  let { accountId, name }: { accountId: string; name: string } = $props();

  let dialog: Dialog;
  let length = $state<Duration>('7d');
  let custom = $state('');
  let minLocal = $state('');
  let reason = $state('');
  let error = $state('');
  let busy = $state(false);

  export function open() {
    length = '7d';
    const now = new Date();
    minLocal = toLocalInput(new Date(now.getTime() + 60_000));
    custom = toLocalInput(new Date(now.getTime() + 14 * 24 * 3_600_000));
    reason = '';
    error = '';
    dialog.open();
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = '';
    if (!reason.trim()) {
      error = 'Enter a reason.';
      return;
    }
    let ends: string | null;
    try {
      ends = endFor(length, new Date(), custom);
    } catch (err) {
      error = (err as Error).message;
      return;
    }
    busy = true;
    try {
      await gql(RESTRICT_AVATAR_UPLOADS, { accountId, reason: reason.trim(), until: ends, removeCurrent: false });
      notify(`Picture uploads restricted ${ends ? `until ${dateTime(ends)}` : 'permanently'}.`);
      dialog.close();
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} class="restrict" titleId="ps-dialog-title" {busy} guard={!!reason.trim()} onsubmit={submit}>
  {#snippet heading()}Stop picture uploads{/snippet}
  <p class="ui-hint lead">Stops <bdi>{name}</bdi> uploading profile pictures. Their pictures stay: remove the reported one separately.</p>
  <div class="ui-field">
    <span class="ui-label" aria-hidden="true">Duration</span>
    <div class="len wide-only"><Segmented label="Duration" size="s" options={DURATIONS} value={length} onchange={(v) => (length = v)} /></div>
    <select class="ui-input narrow-only" aria-label="Duration" bind:value={length}>
      {#each DURATIONS as d (d.value)}<option value={d.value}>{d.label}</option>{/each}
    </select>
    <!-- Always laid out, only hidden until Custom: the dialog keeps its size and place. -->
    <div class="ui-field until" class:off={length !== 'custom'} aria-hidden={length !== 'custom'}>
      <label class="ui-label" for="{dateId}-ends">Ends</label>
      <DateInput id="{dateId}-ends" class="ui-input" type="datetime-local" bind:value={custom} min={minLocal} tabindex={length === 'custom' ? 0 : -1} />
    </div>
  </div>
  <label class="ui-field">
    <span class="ui-label">Reason</span>
    <textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} aria-describedby="ps-reason-hint"></textarea>
    <span class="ui-hint" id="ps-reason-hint">They see this reason in their notification.</span>
  </label>
  <p class="ui-error err" role="alert">{error}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy}>Stop uploads</button>
  {/snippet}
</Dialog>

<style>
  .lead { margin: 0 0 12px; }
  .narrow-only { display: none; }
  @media (max-width: 639.98px) { .wide-only { display: none; } .narrow-only { display: block; } }
  .until { margin-top: 8px; }
  .until.off { visibility: hidden; }
  /* The line is always there, so a message appearing moves nothing. */
  .err { margin: 0; min-height: 1.4em; line-height: 1.4; }
  textarea { resize: vertical; min-height: 72px; width: 100%; }
  .len :global(.seg) { flex-wrap: wrap; overflow: visible; }
</style>
