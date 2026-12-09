<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // Roles, most senior first. Built-in ones are marked: User (everyone holds it), Admin, and the
  // owners' top role (only its holders see it). The API says per role whether you may edit it
  // (below your highest, not one you hold) or give it; the page follows that and says why not.
  // The editor also sets the role's limits (RoleLimits): overrides of the per-account limits for
  // everyone who holds it, saved with setRoleLimits after the role itself.
  import { page } from '$app/state';
  import { tick } from 'svelte';
  import Name from '$lib/components/Name.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import { clean, count, iso } from '$lib/format';
  import { fetchWith, gql } from '$lib/api';
  import { pool } from '$lib/pool';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys, pickInUrl } from '$lib/admin/ui/pick';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import type { RoleFieldsFragment, RoleLimitFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT_ROLES, CREATE_ROLE, DELETE_ROLE, ENTITLEMENT_HOLDERS, LIMIT_DEFAULTS, ROLE_LIMITS, ROLES, SET_ROLE_LIMITS, UPDATE_ROLE } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import State from '$lib/components/State.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can, session } from '$lib/tool/session.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import PermissionPicker from '$lib/admin/PermissionPicker.svelte';
  import { groupsFor } from '$lib/admin/permissions';
  import { summarize } from '$lib/admin/role-effects';
  import RoleLimits from '$lib/admin/RoleLimits.svelte';
  import { dot, hint as colorHint, normalize, PRESETS } from '$lib/admin/role-color';
  import { amount, changed, info, overrides, toInput, toValues, valueProblem } from '$lib/admin/role-limits';

  const L = loader(async ({ fetch }) => {
    const [r, mine] = await Promise.all([
      gql(ROLES, {}, fetch),
      session.me ? gql(ACCOUNT_ROLES, { accountId: session.me.id }, fetch) : Promise.resolve({ accountRoles: [] }),
    ]);
    return { ...r, held: new Set(mine.accountRoles.map((x) => x.id)) };
  });
  const roles = $derived(L.data?.roles ?? null);
  const permissions = $derived(L.data?.permissions ?? []);
  const held = $derived(L.data?.held ?? new Set<string>());
  const manager = $derived(can('roles.manage'));
  // Per-role rate limits: roles.manage, or just roles.limits (which edits the limits and nothing else).
  const mayLimits = $derived(canAny('roles.manage', 'roles.limits'));
  let limitsOnly = $state(false);
  const limitsOnlyFor = (r: RoleFieldsFragment) => !r.editable && !manager && can('roles.limits') && r.builtIn !== 'ROOT' && r.builtIn !== 'USER' && !held.has(r.id);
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
  const sorted = $derived([...(roles ?? [])].sort((a, b) => b.position - a.position));
  // What you may change: only what you hold (the owner holds everything). What the role already
  // allows or denies may always be moved off (and back before saving).
  const before = $derived(new Set([...(editing?.permissions ?? []), ...(editing?.denies ?? [])]));
  const canChange = (k: string) => mine.has(k) || before.has(k);

  const load = () => L.reload();

  function why(r: RoleFieldsFragment): string {
    if (r.builtIn === 'ROOT') return 'The top role has all permissions and can’t be edited.';
    if (held.has(r.id)) return 'You hold this role; a higher-ranked staff member must edit it.';
    if (!manager) return 'Requires the “Manage roles” permission.';
    return 'You can only edit roles ranked below your highest role.';
  }

  // The form as one string, taken when it opens (and again once the limits arrive): differing from
  // it means unsaved changes, so Escape and a click outside ask before discarding.
  const snapshot = () => JSON.stringify([name, description, position, [...allows].sort(), [...denies].sort(), visibility, colorText, limitValues]);
  let opened = $state('');
  const dirty = $derived(opened !== '' && snapshot() !== opened);

  function open(role: RoleFieldsFragment | null, only = false) {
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
        await load();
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
      await load();
    } catch (err) {
      fail(err);
    } finally {
      saving = false;
    }
  }

  async function remove(role: RoleFieldsFragment) {
    try {
      await gql(DELETE_ROLE, { id: role.id });
      notify(`${iso(role.name)} deleted.`);
      // The deleted role was the picked one: drop it from the address, focus the role next to it.
      const wasPicked = role.id === pickedId;
      const at = visible.findIndex((r) => r.id === role.id);
      const nextId = (visible[at + 1] ?? visible[at - 1])?.id;
      await load();
      if (wasPicked) {
        pick(null);
        await tick();
        const rows = grid?.querySelectorAll<HTMLElement>('[data-item]');
        ((nextId ? grid?.querySelector<HTMLElement>(`[data-item="${CSS.escape(nextId)}"]`) : null) ?? rows?.[0])?.focus();
      }
    } catch (err) {
      fail(err);
    }
  }

  // "Emotes 3/3 · Users 1/3": the groups a role touches, instead of a wall of names.
  const summary = (keys: string[]) => summarize(keys, groupsFor(permissions));

  const BUILT_IN: Record<string, string> = { ROOT: 'Top role', ADMIN: 'Built-in', USER: 'Everyone' };

  // The picked role lives in the address (?role=<id>). Its limits and holders load for the panel.
  const pickedId = $derived(page.url.searchParams.get('role'));
  const cur = $derived(sorted.find((r) => r.id === pickedId) ?? null);
  let grid = $state<HTMLElement>();
  const pick = (id: string | null) => void pickInUrl('role', id);
  // Closing the inspector puts focus back on the role's row.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => grid?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }

  let panelLimits = $state<RoleLimitFieldsFragment[] | null>(null);
  let panelLimitsFailed = $state(false);
  let holders = $state<number | null>(null);
  const mayHolders = can('entitlements.view') || can('cosmetics.grant');
  let panelFor = 0;
  $effect(() => {
    const r = cur?.id;
    const kind = cur?.builtIn;
    const n = ++panelFor;
    panelLimits = null;
    panelLimitsFailed = false;
    holders = null;
    if (!r || kind === 'USER') return;
    if (mayLimits)
      gql(ROLE_LIMITS, { id: r })
        .then((x) => n === panelFor && (panelLimits = x.roleLimits))
        .catch(() => n === panelFor && (panelLimitsFailed = true));
    if (mayHolders)
      gql(ENTITLEMENT_HOLDERS, { kind: 'ROLE', id: r })
        .then((x) => n === panelFor && (holders = x.entitlementHolders.filter((g) => g.active).length))
        .catch(() => {});
  });
  // Members per role, for the list (who may see holders).
  let members = $state<Record<string, number>>({});
  $effect(() => {
    if (!roles || !mayHolders) return;
    // Four at a time; leaving the page or a new list drops the rest.
    const queue = pool(4);
    for (const r of roles) {
      if (r.builtIn === 'USER') continue;
      queue
        .run((signal) => gql(ENTITLEMENT_HOLDERS, { kind: 'ROLE', id: r.id }, fetchWith(signal)))
        .then((x) => (members[r.id] = x.entitlementHolders.filter((g) => g.active).length))
        .catch(() => {});
    }
    return () => queue.abort();
  });
  let query = $state('');
  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return q ? sorted.filter((r) => r.name.toLowerCase().includes(q)) : sorted;
  });
  const allowGroups = $derived(cur ? summary(cur.permissions) : []);
  const denyGroups = $derived(cur ? summary(cur.denies) : []);
  const set = $derived(panelLimits ? overrides(panelLimits) : []);
</script>

<svelte:head><title>{cur ? `${iso(cur.name)} - Roles` : 'Roles'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Split label="Role" open={!!cur} onclose={() => pick(null)}>
  <Bar title="Roles" count={roles ? `${count(roles.length)} ${roles.length === 1 ? 'role' : 'roles'}` : null}>
    {#snippet actions()}
      {#if manager}<button class="ui-btn primary small" type="button" onclick={() => open(null)}><Icon name="plus" size={15} />New role</button>{/if}
    {/snippet}
    {#snippet tools()}
      <label class="adm-find grow">
        <Icon name="search" size={15} />
        <span class="sr-only">Filter roles</span>
        <input class="ui-input" type="search" bind:value={query} placeholder="Filter by name…" autocomplete="off" spellcheck="false" maxlength="50" />
      </label>
      {#if roles && query.trim()}<span class="ui-hint adm-num">{count(visible.length)} of {count(roles.length)}</span>{/if}
    {/snippet}
  </Bar>

  <LoadGate source={L} label="Loading roles…">
    {#snippet children()}
      {#if !roles || roles.length === 0}
        <State title="No roles yet." />
      {:else if !visible.length}
        <State title="Nothing matches.">No roles match that name.</State>
      {:else}
        <div class="rhead" aria-hidden="true"><span class="p">Position</span><span>Role</span><span>Flags</span><span class="m">Members</span></div>
        <ul class="adm-rows" bind:this={grid} use:gridKeys aria-label="Roles">
          {#each visible as r, i (r.id)}
            <li>
              <button class="rrow" type="button" data-item={r.id} aria-current={r.id === pickedId ? 'true' : undefined}
                tabindex={(cur && visible.some((x) => x.id === pickedId) ? r.id === pickedId : i === 0) ? 0 : -1} onclick={() => pick(r.id)}>
                <span class="pos adm-num" title="Position">{count(r.position)}</span>
                <span class="nm"><Icon name="check" size={14} /><bdi><Name value={r.name} /></bdi>{#if dot(r.color)}<i class="cdot" style:background={dot(r.color)} title="Role color {r.color}"></i>{/if}</span>
                <span class="adm-flags">
                  {#if r.builtIn}<span>{BUILT_IN[r.builtIn]}</span>{/if}
                  {#if held.has(r.id) || r.builtIn === 'ROOT'}<span class="on">Yours</span>{/if}
                  {#if r.invisible}<span class="inv" title="Never shown publicly, and ignored where roles rank people"><Icon name="eye-off" size={13} />Invisible</span>
                  {:else if r.public}<span title="Shown on the profiles of the people who hold it">On profiles</span>{/if}
                </span>
                <span class="mem adm-num">{r.builtIn === 'USER' ? 'Everyone' : members[r.id] === undefined ? '' : count(members[r.id])}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {/snippet}
  </LoadGate>

  {#snippet empty()}
    <div class="adm-ip-head"><span class="adm-label">Role</span></div>
    <p class="none">Select a role to view its permissions, limits, and members.</p>
  {/snippet}

  {#snippet panel()}
    {#if cur}
      {@const r = cur}
      <div class="adm-ip-head">
        <span class="adm-label">Role</span>
        <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
      </div>
      <div class="adm-ip-body">
        <section class="adm-sec">
          <h2 class="adm-name"><bdi><Name value={r.name} /></bdi>{#if dot(r.color)}<i class="cdot" style:background={dot(r.color)} title="Role color {r.color}"></i>{/if}</h2>
          <ul class="adm-flags">
            {#if r.builtIn}<li>{BUILT_IN[r.builtIn]}</li>{/if}
            {#if held.has(r.id) || r.builtIn === 'ROOT'}<li class="on">Yours</li>{/if}
            {#if r.invisible}<li class="inv"><Icon name="eye-off" size={13} />Invisible</li>
            {:else if r.public}<li>On profiles</li>{/if}
          </ul>
          {#if r.description}<p class="desc"><Name value={r.description} /></p>{/if}
          <dl class="adm-kv">
            <dt>Position</dt><dd>{count(r.position)}</dd>
            {#if r.color}<dt>Color</dt><dd class="ui-mono">{r.color}</dd>{/if}
          </dl>
        </section>
        <section class="adm-sec">
          <h3 class="adm-label">Allows<span class="n">{r.builtIn === 'ROOT' ? 'All' : `${count(r.permissions.length)} of ${count(permissions.length)}`}</span></h3>
          {#if r.builtIn === 'ROOT'}
            <p class="desc">All permissions, including future ones.</p>
          {:else if !allowGroups.length}
            <p class="desc">No permissions allowed.</p>
          {:else}
            <dl class="adm-kv perms">
              {#each allowGroups as g (g.label)}
                <dt>{g.label} <span class="adm-num">{count(g.n)}/{count(g.of)}</span></dt>
                <dd class="txt">{g.names}</dd>
              {/each}
            </dl>
          {/if}
        </section>
        {#if r.builtIn !== 'ROOT'}
          <section class="adm-sec">
            <h3 class="adm-label deny">Denies<span class="n">{count(r.denies.length)}</span></h3>
            {#if !denyGroups.length}
              <p class="desc">No permissions denied.</p>
            {:else}
              <dl class="adm-kv perms deny">
                {#each denyGroups as g (g.label)}
                  <dt>{g.label} <span class="adm-num">{count(g.n)}/{count(g.of)}</span></dt>
                  <dd class="txt">{g.names}</dd>
                {/each}
              </dl>
              <p class="desc">Denied permissions override allows from lower-ranked roles.</p>
            {/if}
          </section>
        {/if}
        {#if r.builtIn === 'USER'}
          <section class="adm-sec">
            <h3 class="adm-label">Limits</h3>
            <p class="desc">Default limits apply to everyone.</p>
          </section>
        {:else if mayLimits}
          <section class="adm-sec">
            <h3 class="adm-label">Limits{#if panelLimits && set.length}<span class="n">{count(set.length)} set</span>{/if}</h3>
            {#if panelLimitsFailed}
              <p class="desc">Couldn’t load this role’s limits.</p>
            {:else if !panelLimits}
              <p class="desc">Loading…</p>
            {:else if !set.length}
              <p class="desc">No custom limits set; defaults apply.</p>
            {:else}
              <dl class="adm-kv">
                {#each set as l (l.key)}<dt>{info(l.key).label}</dt><dd>{amount(l, l.value ?? 0)}</dd>{/each}
              </dl>
            {/if}
          </section>
        {/if}
        <section class="adm-sec">
          <h3 class="adm-label">Members</h3>
          <dl class="adm-kv">
            {#if r.builtIn === 'USER'}
              <dt>Holders</dt><dd class="txt">Everyone</dd>
            {:else if mayHolders}
              <dt>Holders</dt><dd>{holders === null ? '…' : count(holders)}{' '}<a class="txt" href="/admin/entitlements?role={encodeURIComponent(r.id)}">See</a></dd>
            {:else}
              <dt>Holders</dt><dd class="txt">Not shown</dd>
            {/if}
          </dl>
        </section>
        <section class="adm-sec">
          {#if r.editable}
            <div class="adm-acts row">
              <button class="ui-btn secondary small" type="button" onclick={() => open(r)}><Icon name="pencil" size={14} />Edit</button>
              {#if !r.builtIn}<Confirm small label="Delete" name={clean(r.name)} confirm="Click again to delete" onconfirm={() => remove(r)} />{/if}
            </div>
          {:else}
            {#if limitsOnlyFor(r)}
              <div class="adm-acts row">
                <button class="ui-btn secondary small" type="button" onclick={() => open(r, true)}><Icon name="pencil" size={14} />Edit limits</button>
              </div>
            {:else}
              <p class="locked"><Icon name="lock" size={14} />{why(r)}</p>
            {/if}
          {/if}
        </section>
      </div>
    {/if}
  {/snippet}
</Split>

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
  /* One flush row per role: position, name, flags, members (mono). Picked = bold name + accent tick. */
  .rhead, .rrow { display: grid; grid-template-columns: 72px minmax(120px, 1.2fr) minmax(0, 1.6fr) 96px; align-items: center; gap: 12px; padding: 0 12px; }
  .rhead { min-height: 32px; font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .rhead .p, .rhead .m, .pos, .mem { text-align: right; }
  .rrow { width: 100%; height: 44px; border: 0; background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .pos, .mem { color: var(--muted); }
  .nm { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: var(--t-small); font-weight: 500; }
  .nm :global(svg) { display: none; color: var(--accent-text); flex: none; }
  .nm bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rrow[aria-current='true'] .nm { font-weight: 700; }
  .rrow[aria-current='true'] .nm :global(svg) { display: block; }
  .rrow:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .rrow:hover { background: var(--row-hover); } }
  @media (max-width: 719.98px) {
    .rhead, .rrow { grid-template-columns: 84px minmax(0, 1fr) auto; }
    .rhead span:nth-child(3), .rrow .adm-flags { display: none; }
    .rrow { height: 48px; }
  }

  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }
  .desc { margin: 0; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; }
  .perms { grid-template-columns: minmax(0, 1fr); }
  .perms dt { padding-bottom: 0; border-bottom: 0; color: var(--text); font-weight: 600; }
  .perms dt .adm-num { margin-left: 6px; font-weight: 500; color: var(--dim); }
  .perms dd { padding-top: 2px; text-align: left; font-weight: 400; font-size: var(--t-fine); line-height: 1.5; color: var(--muted); }
  .locked { display: flex; gap: 8px; align-items: flex-start; margin: 0; font-size: var(--t-small); color: var(--muted); }
  .locked :global(svg) { flex: none; margin-top: 2px; }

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
  .inv { display: inline-flex; align-items: center; gap: 4px; }
  .inv :global(svg) { color: var(--dim); }
  .deny, .perms.deny dt { color: var(--red); }
  .perms.deny dd { color: var(--muted); }
  .count { margin-left: 6px; font-weight: 500; letter-spacing: 0; text-transform: none; }
  .vis { display: grid; gap: 8px; margin: 0; padding: 0; border: 0; min-width: 0; }
  .vis legend { padding: 0; margin-bottom: 2px; }
</style>
