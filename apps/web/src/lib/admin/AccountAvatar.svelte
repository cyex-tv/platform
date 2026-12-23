<script lang="ts">
  // An account's profile picture on its staff page (ADR 0051), in the Moderation tab: the picture
  // it has set (and whether it shows now), Remove (avatars.remove: a reason, the picture's files
  // are deleted for every account holding the same file, the account is told in a short neutral
  // note), and the stop on uploading (avatars.restrict: until a day you pick or for good, a reason,
  // optionally removing the current picture too), with who placed it, when, why, and Lift.
  import { gql } from '$lib/api';
  import DateInput from '$lib/components/DateInput.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { AdminAvatarFieldsFragment } from '$lib/gql/graphql';
  import { date, dateTime, toLocalInput } from '$lib/format';
  import { ACCOUNT_AVATAR, LIFT_AVATAR_RESTRICTION, REMOVE_ACCOUNT_AVATAR, RESTRICT_AVATAR_UPLOADS } from '$lib/queries';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import AccountLink from './AccountLink.svelte';
  import { DURATIONS, endFor, type Duration } from './restrictions';
  import Box from './ui/Box.svelte';
  import PanelState from './ui/PanelState.svelte';
  const dateId = $props.id();

  type Props = { accountId: string; name: string; self?: boolean };
  let { accountId, name, self = false }: Props = $props();

  const mayRemove = can('avatars.remove');
  const mayRestrict = can('avatars.restrict');

  let info = $state<AdminAvatarFieldsFragment | null>(null);
  let problem = $state(false);
  let busy = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_AVATAR, { accountId })).accountAvatar;
      if (mine === seq) info = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    info = null;
    load();
  });

  const current = $derived(info?.current ?? null);
  const restriction = $derived(info?.restriction ?? null);

  // One dialog for both: removing the picture, or stopping uploads (optionally removing it too).
  let dialog: Dialog;
  let mode = $state<'remove' | 'restrict'>('remove');
  let length = $state<Duration>('7d');
  let custom = $state('');
  let minLocal = $state('');
  let reason = $state('');
  let alsoRemove = $state(false);
  let error = $state('');

  function open(m: 'remove' | 'restrict') {
    mode = m;
    length = '7d';
    const now = new Date();
    minLocal = toLocalInput(new Date(now.getTime() + 60_000));
    custom = toLocalInput(new Date(now.getTime() + 14 * 24 * 3_600_000));
    reason = '';
    alsoRemove = false;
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
    let ends: string | null = null;
    if (mode === 'restrict') {
      try {
        ends = endFor(length, new Date(), custom);
      } catch (err) {
        error = (err as Error).message;
        return;
      }
    }
    busy = true;
    try {
      if (mode === 'remove') {
        await gql(REMOVE_ACCOUNT_AVATAR, { accountId, reason: reason.trim() });
        await load();
        notify('Picture removed. The account was told.');
      } else {
        info = (await gql(RESTRICT_AVATAR_UPLOADS, { accountId, reason: reason.trim(), until: ends, removeCurrent: alsoRemove })).restrictAvatarUploads;
        notify(`Picture uploads restricted ${ends ? `until ${dateTime(ends)}` : 'permanently'}${alsoRemove ? ', and the picture removed' : ''}.`);
      }
      dialog.close();
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }

  async function lift() {
    if (busy) return;
    busy = true;
    try {
      info = (await gql(LIFT_AVATAR_RESTRICTION, { accountId })).liftAvatarRestriction;
      notify('Restriction lifted: Picture uploads.');
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<Box title="Profile picture">
  {#if problem || !info}
    <PanelState {problem} what="profile picture" onretry={load} />
  {:else}
    <div class="adm-lv pic">
      <span class="media">
        {#if current?.state === 'READY'}
          <Avatar src={current.files.animatedUrl ?? current.files.staticUrl} animated={current.animated} {name} size={48} tone="tool" />
        {:else}
          <Avatar src={null} {name} size={48} tone="tool" />
        {/if}
      </span>
      <span class="l">
        <strong>{current ? 'Custom picture' : 'No custom picture'}</strong>
        <small>
          {#if current}
            {current.state === 'PROCESSING' ? 'Processing' : current.state === 'FAILED' ? "Couldn't be processed" : `Uploaded ${date(current.createdAt)}`}{current.animated ? ' · animated' : ''} · {info.shown ? 'Shows now' : 'Hidden: not subscribed'}
          {:else}
            Shows their Twitch or Kick picture
          {/if}
          {#if info.pictures > 0}{' · '}{info.pictures} kept{/if}
        </small>
      </span>
      <div class="v end">
        {#if mayRemove && current && !self}
          <button class="ui-btn danger small" type="button" disabled={busy} onclick={() => open('remove')}>Remove picture</button>
        {/if}
      </div>
    </div>

    <div class="adm-lv hold">
      <span class="l">
        <strong class:hot={!!restriction}>Block picture uploads</strong>
        <small class:hot={!!restriction}>
          {#if restriction}
            Can’t upload profile pictures {#if restriction.until}until <span class="ui-num">{dateTime(restriction.until)}</span>{:else}permanently{/if}
          {:else}
            Prevent uploading custom profile pictures.
          {/if}
        </small>
      </span>
      <div class="v end">
        <input class="ui-switch" type="checkbox" role="switch" aria-label="Block picture uploads" checked={!!restriction} disabled={!mayRestrict || self || busy}
          onchange={(e) => { e.currentTarget.checked = !!restriction; if (restriction) lift(); else open('restrict'); }} />
      </div>
    </div>
    {#if restriction}
      <p class="why" data-testid="avatar-restriction">
        <span class="reason">{restriction.reason}</span>
        <span class="ui-hint">Placed <span class="ui-num">{dateTime(restriction.createdAt)}</span>{#if restriction.createdBy}{' by '}<AccountLink id={restriction.createdBy.id} name={restriction.createdBy.displayName} />{/if}</span>
      </p>
    {/if}
    {#if self}<p class="box-none">You can’t act on your own picture here.</p>{/if}
    {#if !mayRemove && !mayRestrict}<p class="box-none">Needs Remove profile pictures or Restrict picture uploads to change.</p>{/if}
  {/if}
</Box>

<Dialog bind:this={dialog} class="restrict" titleId="av-dialog-title" {busy} guard={!!reason.trim()} onsubmit={submit}>
  {#snippet heading()}{mode === 'remove' ? 'Remove profile picture' : 'Restrict: Picture uploads'}{/snippet}
  {#if mode === 'remove'}
    <p class="ui-hint lead">Their Twitch or Kick picture shows instead. The file is deleted, also for any account that uploaded the same file, and they get a short note.</p>
  {:else}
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
    {#if mayRemove && current}
      <label class="ui-check also"><input type="checkbox" bind:checked={alsoRemove} /> <span>Also remove the current picture</span></label>
    {/if}
  {/if}
  <label class="ui-field">
    <span class="ui-label">Reason</span>
    <textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} aria-describedby="av-reason-hint"></textarea>
    <span class="ui-hint" id="av-reason-hint">{mode === 'remove' ? 'They see this reason in their notification.' : 'Visible to staff only.'}</span>
  </label>
  <p class="ui-error err" role="alert">{error}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn {mode === 'remove' ? 'danger' : 'primary'}" type="submit" disabled={busy}>{mode === 'remove' ? 'Remove picture' : 'Restrict'}</button>
  {/snippet}
</Dialog>

<style>
  .adm-lv.pic { grid-template-columns: 48px minmax(0, 1fr) auto; }
  .adm-lv.hold { grid-template-columns: minmax(0, 1fr) auto; }
  .media { display: inline-flex; }
  .l strong { font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .l small.hot { color: var(--text); font-weight: 600; }
  .v.end { justify-content: flex-end; flex-wrap: nowrap; }
  .why { display: grid; gap: 2px; margin: 0; padding: 0 0 8px; }
  .reason { overflow-wrap: anywhere; font-size: var(--t-small); color: var(--muted); }
  .lead { margin: 0 0 12px; }
  .also { margin: 4px 0 12px; }
  .narrow-only { display: none; }
  @media (max-width: 639.98px) { .wide-only { display: none; } .narrow-only { display: block; } }
  .until { margin-top: 8px; }
  .until.off { visibility: hidden; }
  /* The line is always there, so a message appearing moves nothing. */
  .err { margin: 0; min-height: 1.4em; line-height: 1.4; }
  textarea { resize: vertical; min-height: 72px; width: 100%; }
  .len :global(.seg) { flex-wrap: wrap; overflow: visible; }
</style>
