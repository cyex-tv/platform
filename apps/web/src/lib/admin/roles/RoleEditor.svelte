<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // The role form: create or edit a role, plus its limits (saved with setRoleLimits after the role
  // itself). `open()` is called by the page; `onsaved` reloads the list. An edit sends only the fields
  // that were changed, and nothing when someone else changed one of those since the form was opened.
  import { count, iso } from '$lib/format';
  import { gql } from '$lib/api';
  import type { RoleFieldsFragment, RoleLimitFieldsFragment } from '$lib/gql/graphql';
  import { changedSince, onlyChanged } from '$lib/admin/only-changed';
  import { CREATE_ROLE, LIMIT_DEFAULTS, ROLE_LIMITS, ROLES, SET_ROLE_LIMITS, UPDATE_ROLE } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import ColorPicker from '$lib/components/ColorPicker.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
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
  const visibilityOf = (r: RoleFieldsFragment): Visibility => (r.invisible ? 'invisible' : r.public ? 'profiles' : 'hidden');
  const visibilityInput = (v: Visibility) => ({ public: v === 'profiles', invisible: v === 'invisible' });
  const VISIBILITY: { value: Visibility; label: string; hint: string }[] = [
    { value: 'profiles', label: 'On profiles', hint: 'Everyone sees it on the profile of anyone who holds it.' },
    { value: 'hidden', label: 'Not on profiles', hint: 'Holders and staff see it; it still ranks people where roles order them.' },
    { value: 'invisible', label: 'Invisible', hint: 'Never shown on profiles or user cards, and ignored wherever roles rank people (like the channels on an emote page). Staff and holders still see it.' },
  ];
  // The colour as typed ('' = none); `colorValue` is it as #rrggbb, or null when empty or not a colour.
  let colorText = $state('');
  let saving = $state(false);
  let tried = $state(false);
  /** What someone else changed since the form was opened: said in the form, and nothing is saved. */
  let conflict = $state('');
  // The role's limits: what the API said, and the boxes as typed. null while loading or when
  // they couldn't be read (the rest of the role still saves).
  let limits = $state<RoleLimitFieldsFragment[] | null>(null);
  let limitsFailed = $state(false);
  let limitValues = $state<Record<string, string>>({});
  let limitsBefore: Record<string, string> = {};
  let limitsFor = 0;
  const MAX_POS = 999_999;
  const userRole = $derived(editing?.builtIn === 'USER');
  /** Your highest role stays where it is: someone above you moves it. */
  const fixed = $derived(!!editing && !userRole && !editing.movable);
  const nameError = $derived(tried && !name.trim() ? 'Enter a name.' : null);
  const posOk = $derived(userRole || (Number.isInteger(position) && position >= 1 && position <= MAX_POS));
  const posError = $derived(tried && !posOk ? `Enter a position from 1 to ${count(MAX_POS)}.` : null);
  const colorValue = $derived(normalize(colorText));
  const sample = $derived(session.me?.identities[0]?.displayName || 'quietoak');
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
    conflict = '';
    name = role?.name ?? '';
    description = role?.description ?? '';
    position = role?.position ?? 10;
    allows = [...(role?.permissions ?? [])];
    denies = [...(role?.denies ?? [])];
    // A new role shows on profiles; an existing one keeps what it has.
    visibility = role ? visibilityOf(role) : 'profiles';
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

  /** A role's fields as the form has them. */
  const fieldsOf = (r: RoleFieldsFragment) => ({ name: r.name, description: r.description ?? '', position: r.position, permissions: r.permissions, denies: r.denies, visibility: visibilityOf(r), color: r.color ?? '' });
  type Fields = ReturnType<typeof fieldsOf>;
  const WORD: Record<keyof Fields, string> = { name: 'name', description: 'description', position: 'position', permissions: 'permissions', denies: 'permissions', visibility: 'visibility', color: 'color' };

  /** The words for what someone else changed among what is about to be sent, '' when nothing. Permissions and denies go together: moving one between them touches both. */
  async function changedMeanwhile(role: RoleFieldsFragment, patch: Partial<Fields>, withLimits: boolean): Promise<string> {
    const keys = new Set(Object.keys(patch) as (keyof Fields)[]);
    if (keys.has('permissions') || keys.has('denies')) keys.add('permissions').add('denies');
    const [now, limitsNow] = await Promise.all([
      keys.size ? gql(ROLES, {}).then((r) => r.roles.find((x) => x.id === role.id)) : null,
      withLimits ? gql(ROLE_LIMITS, { id: role.id }).then((r) => r.roleLimits) : null,
    ]);
    const words = now ? changedSince(fieldsOf(role), fieldsOf(now), [...keys], patch).map((k) => WORD[k]) : [];
    if (limitsNow && [limitsBefore, limitValues].every((v) => changed(v, toValues(limitsNow), limitsNow))) words.push('limits');
    const said = [...new Set(words)];
    return said.length > 1 ? `${said.slice(0, -1).join(', ')} and ${said[said.length - 1]}` : (said[0] ?? '');
  }

  /** Saves what was changed of an existing role. False when someone else changed the same. */
  async function saveEdit(role: RoleFieldsFragment, patch: Partial<Fields>): Promise<boolean> {
    const newLimits = limits && changed(limitsBefore, limitValues, limits) ? toInput(limitValues, limits) : null;
    const clash = await changedMeanwhile(role, patch, !!newLimits);
    if (clash) {
      conflict = `Someone else changed the ${clash} of this role since you opened it, so nothing was saved. Close this and open the role again.`;
      void onsaved();
      return false;
    }
    let saved = role;
    if (Object.keys(patch).length) {
      const { visibility: choice, ...rest } = patch;
      saved = (await gql(UPDATE_ROLE, { id: role.id, input: choice ? { ...rest, ...visibilityInput(choice) } : rest })).updateRole;
    }
    if (newLimits) await saveLimits(saved, newLimits);
    return true;
  }

  /** The limits, once the role itself is saved. When they fail the form goes on from that role: saving again sends only them. */
  async function saveLimits(saved: RoleFieldsFragment, input: ReturnType<typeof toInput>) {
    try {
      await gql(SET_ROLE_LIMITS, { id: saved.id, limits: input });
    } catch (err) {
      editing = saved;
      void onsaved();
      throw err;
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    tried = true;
    conflict = '';
    if (limitsOnly && editing) {
      if (!limitsOk) return;
      saving = true;
      try {
        if (!(await saveEdit(editing, {}))) return;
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
      const form: Fields = { name: name.trim(), description: description.trim(), position, permissions: allows, denies, visibility, color: colorValue ?? '' };
      if (editing) {
        if (!(await saveEdit(editing, onlyChanged(fieldsOf(editing), form)))) return;
      } else {
        const { visibility: choice, ...rest } = form;
        const made = (await gql(CREATE_ROLE, { input: { ...rest, ...visibilityInput(choice), description: form.description || null, color: colorValue } })).createRole;
        if (limits && changed(limitsBefore, limitValues, limits)) await saveLimits(made, toInput(limitValues, limits));
      }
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
        <input class="ui-input ui-mono num" type="number" bind:value={position} min="1" max={MAX_POS} disabled={userRole || fixed}
          aria-invalid={posError ? 'true' : undefined} aria-describedby={posError ? 'role-pos-err' : fixed ? 'role-pos-fixed' : undefined} />
        {#if posError}<span class="ui-error" id="role-pos-err">{posError}</span>{/if}
      </label>
    </div>
    {#if fixed}<span class="ui-hint" id="role-pos-fixed">This is your highest role, so only someone above you can move or delete it.</span>{/if}
    <label class="ui-field">
      <span class="ui-label">Description</span>
      <input class="ui-input" bind:value={description} maxlength="200" />
    </label>
    <div class="ui-field" role="group" aria-labelledby="role-color-label">
      <span class="ui-label" id="role-color-label">Color</span>
      <ColorPicker label="Color" bind:text={colorText} value={colorValue} presets={PRESETS} invalid={!!colorError} describedby="role-color-hint" />
      <!-- How it looks on someone who holds it, on both themes. -->
      <div class="tries" role="group" aria-label="Preview">
        {#each ['dark', 'light'] as theme (theme)}
          <div class="try" data-theme={theme}>
            <span class="ring" style:background={colorValue}><span class="gap"><Avatar src={null} name={sample} size={32} /></span></span>
            <PaintedName name={sample} paint={null} badge={null} color={colorValue} />
            <span class="chip">{#if colorValue}<i class="cdot" style:background={colorValue}></i>{/if}<bdi>{name.trim() || 'Role'}</bdi></span>
          </div>
        {/each}
      </div>
      <span class={colorError ? 'ui-error' : 'ui-hint'} id="role-color-hint">{colorError ?? (colorValue ? colorHint(colorValue) : 'Optional. A person’s name and the border of their picture take the color of their highest role that has one and shows on profiles.')}</span>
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
    {#if conflict}<p class="ui-error clash" role="alert">{conflict}</p>{/if}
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
  .cdot { display: inline-block; flex: none; width: 10px; height: 10px; border-radius: 50%; }
  .tries { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; margin-top: 6px; }
  .try { display: flex; align-items: center; gap: 10px; min-width: 0; height: 56px; padding: 0 12px; border: 1px solid var(--border); border-radius: var(--radius); background: var(--bg); color: var(--text); font-weight: 600; }
  .ring { display: inline-grid; flex: none; padding: 2px; border-radius: calc(var(--radius) + 4px); background: var(--border); }
  .gap { display: inline-grid; padding: 2px; border-radius: calc(var(--radius) + 2px); background: var(--bg); }
  .chip { display: inline-flex; align-items: center; gap: 6px; min-width: 0; height: 22px; padding: 0 7px; border-radius: var(--radius); background: var(--neutral-chip); color: var(--muted); font-size: 12px; }
  .chip bdi { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (max-width: 479.98px) { .tries { grid-template-columns: minmax(0, 1fr); } }
  .clash { flex: 1 1 260px; min-width: 0; margin: 0; }
  .vis { display: grid; gap: 8px; margin: 0; padding: 0; border: 0; min-width: 0; }
  .vis legend { padding: 0; margin-bottom: 2px; }
</style>
