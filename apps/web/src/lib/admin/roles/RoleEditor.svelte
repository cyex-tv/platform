<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // The role form: create or edit a role, plus its limits (saved with setRoleLimits after the role
  // itself). `open()` is called by the page; `onsaved` reloads the list.
  import { count, iso } from '$lib/format';
  import { gql } from '$lib/api';
  import type { RoleFieldsFragment, RoleLimitFieldsFragment } from '$lib/gql/graphql';
  import { CREATE_ROLE, LIMIT_DEFAULTS, ROLE_LIMITS, SET_ROLE_LIMITS, UPDATE_ROLE } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import PermissionPicker from '$lib/admin/PermissionPicker.svelte';
  import RoleLimits from '$lib/admin/RoleLimits.svelte';
  import { hint as colorHint, normalize, PRESETS } from '$lib/admin/role-color';
  import { changed, toInput, toValues, valueProblem } from '$lib/admin/role-limits';

  let { permissions, mayLimits, onsaved }: { permissions: string[]; mayLimits: boolean; onsaved: () => Promise<unknown> | unknown } = $props();

  let limitsOnly = $state(false);
  let dialog: Dialog;
  let editing = $state<RoleFieldsFragment | null>(null);
  let name = $state('');
  let description = $state('');
  let position = $state(10);
  let allows = $state<string[]>([]);
  let denies = $state<string[]>([]);
  // Who sees the role: on its holders' profiles, not on them, or invisible (never shown, and
  // ignored wherever roles rank people). One choice, saved as the API's `public` and `invisible`.
  type Visibility = 'profiles' | 'hidden' | 'invisible';
  let visibility = $state<Visibility>('profiles');
  const invisible = $derived(visibility === 'invisible');
  const shown = $derived(visibility === 'profiles');
  const VISIBILITY: { value: Visibility; label: string; hint: string }[] = [
    { value: 'profiles', label: 'On profiles', hint: 'Everyone sees it on the profile of anyone who holds it.' },
    { value: 'hidden', label: 'Not on profiles', hint: 'Holders and staff see it; it still ranks people where roles order them.' },
    { value: 'invisible', label: 'Invisible', hint: 'Never shown on profiles or user cards, and ignored wherever roles rank people (like the channels on an emote page). Staff and holders still see it.' },
  ];
  // The colour as typed ('' = none); `colorValue` is it as #rrggbb, or null when empty or not a colour.
  let colorText = $state('');
  let saving = $state(false);
  let tried = $state(false);
  // The role's limits: what the API said, and the boxes as typed. null while loading or when
  // they couldn't be read (the rest of the role still saves).
  let limits = $state<RoleLimitFieldsFragment[] | null>(null);
  let limitsFailed = $state(false);
  let limitValues = $state<Record<string, string>>({});
  let limitsBefore: Record<string, string> = {};
  let limitsFor = 0;
  const MAX_POS = 999_999;
  const userRole = $derived(editing?.builtIn === 'USER');
  const nameError = $derived(tried && !name.trim() ? 'Enter a name.' : null);
  const posOk = $derived(userRole || (Number.isInteger(position) && position >= 1 && position <= MAX_POS));
  const posError = $derived(tried && !posOk ? `Enter a position from 1 to ${count(MAX_POS)}.` : null);
  const colorValue = $derived(normalize(colorText));
  const colorError = $derived(colorText.trim() && !colorValue ? 'Use a hex color like #3b82f6.' : null);
  const limitsOk = $derived((limits ?? []).every((l) => !valueProblem(limitValues[l.key], l)));

  const mine = $derived(new Set(session.me?.permissions ?? []));
  // What you may change: only what you hold (the owner holds everything). What the role already
  // allows or denies may always be moved off (and back before saving).
  const before = $derived(new Set([...(editing?.permissions ?? []), ...(editing?.denies ?? [])]));
  const canChange = (k: string) => mine.has(k) || before.has(k);

  // The form as one string, taken when it opens (and again once the limits arrive): differing from
  // it means unsaved changes, so Escape and a click outside ask before discarding.
  const snapshot = () => JSON.stringify([name, description, position, [...allows].sort(), [...denies].sort(), visibility, colorText, limitValues]);
  let opened = $state('');
  const dirty = $derived(opened !== '' && snapshot() !== opened);

  function openForm(role: RoleFieldsFragment | null, only = false) {
    editing = role;
    limitsOnly = only;
    tried = false;
    name = role?.name ?? '';
    description = role?.description ?? '';
    position = role?.position ?? 10;
    allows = [...(role?.permissions ?? [])];
    denies = [...(role?.denies ?? [])];
    // A new role shows on profiles; an existing one keeps what it has.
    visibility = !role ? 'profiles' : role.invisible ? 'invisible' : role.public ? 'profiles' : 'hidden';
    colorText = role?.color ?? '';
    limits = null;
    limitsFailed = false;
    limitValues = {};
    limitsBefore = {};
    opened = snapshot();
    if (mayLimits && role?.builtIn !== 'USER') void loadLimits(role);
    dialog.open();
  }

  async function loadLimits(role: RoleFieldsFragment | null) {
    const mine = ++limitsFor;
    try {
      const got = role ? (await gql(ROLE_LIMITS, { id: role.id })).roleLimits : (await gql(LIMIT_DEFAULTS, {})).limitDefaults;
      if (mine !== limitsFor) return;
      // Only when nothing was typed meanwhile: the limits arriving are not a change.
      const untouched = !dirty;
      limits = got;
      limitValues = toValues(got);
      limitsBefore = { ...limitValues };
      if (untouched) opened = snapshot();
    } catch {
      if (mine === limitsFor) limitsFailed = true;
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    if (limitsOnly && editing) {
      if (!limitsOk) return;
      saving = true;
      try {
        if (limits && changed(limitsBefore, limitValues, limits)) await gql(SET_ROLE_LIMITS, { id: editing.id, limits: toInput(limitValues, limits) });
        notify(`${editing.name} saved.`);
        dialog.close();
        await onsaved();
      } catch (err) {
        fail(err);
      } finally {
        saving = false;
      }
      return;
    }
    if (!name.trim() || !posOk || !limitsOk || colorError) return;
    saving = true;
    try {
      let id: string;
      if (editing) {
        id = (await gql(UPDATE_ROLE, {
          id: editing.id,
          input: { name: name.trim(), description: description.trim(), position: userRole ? null : position, permissions: allows, denies, public: invisible ? false : shown, invisible, color: colorValue ?? '' },
        })).updateRole.id;
      } else {
        id = (await gql(CREATE_ROLE, {
          input: { name: name.trim(), description: description.trim() || null, position, permissions: allows, denies, public: invisible ? false : shown, invisible, color: colorValue },
        })).createRole.id;
      }
      if (limits && changed(limitsBefore, limitValues, limits)) await gql(SET_ROLE_LIMITS, { id, limits: toInput(limitValues, limits) });
      notify(`${name.trim()} ${editing ? 'saved' : 'created'}.`);
      dialog.close();
      await onsaved();
    } catch (err) {
      fail(err);
    } finally {
      saving = false;
    }
  }

  export function open(role: RoleFieldsFragment | null, only = false) {
    openForm(role, only);
  }
</script>

<Dialog bind:this={dialog} wide class="role-dialog" title={editing ? (limitsOnly ? `Edit limits of ${iso(editing.name)}` : `Edit ${iso(editing.name)}`) : 'New role'} titleId="role-title" busy={saving} guard={dirty} onsubmit={save}>
  {#if userRole}<p class="ui-hint">Every account holds this role, so permissions set here apply to everyone. Its position is fixed at 0.</p>{/if}
  {#if !limitsOnly}
  <section class="grp">
    <h3 class="adm-label">Basics</h3>
    <div class="two">
      <label class="ui-field">
        <span class="ui-label">Name</span>
        <input class="ui-input" bind:value={name} maxlength="50" aria-invalid={nameError ? 'true' : undefined} aria-describedby={nameError ? 'role-name-err' : undefined} />
        {#if nameError}<span class="ui-error" id="role-name-err">{nameError}</span>{/if}
      </label>
      <label class="ui-field">
        <span class="ui-label">Position</span>
        <input class="ui-input ui-mono num" type="number" bind:value={position} min="1" max={MAX_POS} disabled={userRole}
          aria-invalid={posError ? 'true' : undefined} aria-describedby={posError ? 'role-pos-err' : undefined} />
        {#if posError}<span class="ui-error" id="role-pos-err">{posError}</span>{/if}
      </label>
    </div>
    <label class="ui-field">
      <span class="ui-label">Description</span>
      <input class="ui-input" bind:value={description} maxlength="200" />
    </label>
    <div class="ui-field" role="group" aria-labelledby="role-color-label">
      <span class="ui-label" id="role-color-label">Color</span>
      <div class="cpick">
        <ul class="swatches" aria-label="Preset colors">
          {#each PRESETS as c (c.hex)}
            <li><button class="swatch" type="button" style:background={c.hex} aria-label={c.name} aria-pressed={colorValue === c.hex} title={c.name} onclick={() => (colorText = c.hex)}></button></li>
          {/each}
        </ul>
        <input class="ui-input ui-mono hex" bind:value={colorText} placeholder="#3b82f6" maxlength="7" spellcheck="false" autocomplete="off" aria-label="Hex color"
          aria-invalid={colorError ? 'true' : undefined} aria-describedby="role-color-hint" />
        {#if colorText}<button class="ui-btn secondary small" type="button" onclick={() => (colorText = '')}>Clear</button>{/if}
        <span class="chip" aria-label="Preview"><i class="cdot" style:background={colorValue ?? 'transparent'} class:none={!colorValue}></i><bdi>{name.trim() || 'Role'}</bdi></span>
      </div>
      <span class={colorError ? 'ui-error' : 'ui-hint'} id="role-color-hint">{colorError ?? (colorValue ? colorHint(colorValue) : 'Optional. The ring around the profile picture uses the color of the person’s highest role that has one.')}</span>
    </div>
    {#if !userRole}
      <fieldset class="vis">
        <legend class="adm-label">Visibility</legend>
        {#each VISIBILITY as v (v.value)}
          <label class="ui-check">
            <input type="radio" name="role-visibility" value={v.value} bind:group={visibility} />
            <span>{v.label} <span class="ui-hint">{v.hint}</span></span>
          </label>
        {/each}
      </fieldset>
    {/if}
  </section>
  <section class="grp">
    <h3 class="adm-label" id="perm-label">Permissions <span class="ui-num count">{count(allows.length)} allowed · {count(denies.length)} denied</span></h3>
    <div role="group" aria-labelledby="perm-label">
      <PermissionPicker available={permissions} bind:allows bind:denies canChange={canChange} noDeny={userRole} />
    </div>
    <span class="ui-hint">Allow or Deny sets a permission for this role; Inherit defers to lower roles. A user’s highest role with Allow or Deny wins, so Deny overrides Allow from lower roles. Hover or focus a permission for details.</span>
    {#if userRole}<span class="ui-hint">Deny isn’t available here because the User role is lowest and can’t override higher roles.</span>{/if}
  </section>
  {/if}
  {#if mayLimits}
    <section class="grp">
      <h3 class="adm-label" id="limits-label">Limits</h3>
      {#if userRole}
        <span class="ui-hint">Default limits apply to everyone. Set custom limits on a role to raise or lower them for its members.</span>
      {:else if limitsFailed}
        <span class="ui-hint">Couldn’t load this role’s limits. The rest of the role still saves; try again to edit them.</span>
      {:else if !limits}
        <span class="ui-hint">Loading limits…</span>
      {:else}
        <div role="group" aria-labelledby="limits-label">
          <RoleLimits {limits} bind:values={limitValues} {tried} />
        </div>
        <span class="ui-hint">Leave empty to keep the default (shown in gray). Accounts with several roles get the highest limit among them.</span>
      {/if}
    </section>
  {/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={saving}>{saving ? 'Saving…' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  :global(.ui-dialog.role-dialog.wide) { width: min(860px, calc(100vw - 24px)); }
  .grp { display: grid; gap: 6px; }
  .grp + .grp { padding-top: 14px; border-top: 1px solid var(--border); }
  .two { display: grid; grid-template-columns: minmax(0, 1fr) 130px; gap: 12px; }
  .num { text-align: right; }
  .cdot { display: inline-block; flex: none; width: 10px; height: 10px; border-radius: 50%; margin-left: 6px; }
  .cdot.none { border: 1px dashed var(--border-strong); margin-left: 0; }
  .cpick { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .swatches { list-style: none; margin: 0; padding: 0; display: flex; flex: 1 0 100%; gap: 6px; } /* its own row: the hex field and Clear below it share one height */
  .swatch { width: 24px; height: 24px; padding: 0; border: 2px solid var(--bg); border-radius: 50%; cursor: pointer; box-shadow: 0 0 0 1px var(--border-strong); }
  .swatch[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--text); }
  .swatch:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .hex { width: 110px; }
  .chip { display: inline-flex; align-items: center; gap: 6px; height: 22px; padding: 0 7px; border-radius: var(--radius); background: var(--neutral-chip); color: var(--muted); font-size: 12px; font-weight: 600; }
  .chip .cdot { margin-left: 0; }
  :global(html[data-input='touch']) .swatch { width: 32px; height: 32px; }
  .vis { display: grid; gap: 8px; margin: 0; padding: 0; border: 0; min-width: 0; }
  .vis legend { padding: 0; margin-bottom: 2px; }
</style>
