<script lang="ts">
  // Roles, most senior first. Built-in ones are marked: User (everyone holds it), Admin, and the
  // owners' top role (only its holders see it). The API says per role whether you may edit it
  // (below your highest or one you hold, not locked), move and delete it, lock it (the owner only) or give
  // it; the page follows that and says why not.
  // The editor also sets the role's limits (RoleLimits): overrides of the per-account limits for
  // everyone who holds it, saved with setRoleLimits after the role itself.
  import { page } from '$app/state';
  import { tick } from 'svelte';
  import Name from '$lib/components/Name.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { count, iso } from '$lib/format';
  import { fetchWith, gql } from '$lib/api';
  import { pool } from '$lib/pool';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys, pickInUrl } from '$lib/admin/ui/pick';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import type { RoleFieldsFragment, RoleLimitFieldsFragment } from '$lib/gql/graphql';
  import { refreshRoleColors } from '$lib/profile/role-refresh';
  import { ACCOUNT_ROLES, DELETE_ROLE, ENTITLEMENT_HOLDERS, ROLE_LIMITS, ROLES, SET_ROLE_LOCKED } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import State from '$lib/components/State.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can, session } from '$lib/tool/session.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { groupsFor } from '$lib/admin/permissions';
  import { summarize } from '$lib/admin/role-effects';
  import { dot } from '$lib/admin/role-color';
  import RoleEditor from '$lib/admin/roles/RoleEditor.svelte';
  import RolePanel from '$lib/admin/roles/RolePanel.svelte';
  import { BUILT_IN } from '$lib/admin/roles/built-in';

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
  const limitsOnlyFor = (r: RoleFieldsFragment) => !r.editable && !manager && can('roles.limits') && r.builtIn !== 'ROOT' && r.builtIn !== 'USER' && !r.locked;
  let editor: RoleEditor;

  const sorted = $derived([...(roles ?? [])].sort((a, b) => b.position - a.position));

  const load = () => L.reload();
  const saved = () => {
    refreshRoleColors();
    return load();
  };

  function why(r: RoleFieldsFragment): string {
    if (r.builtIn === 'ROOT') return 'The top role has all permissions and can’t be edited.';
    if (r.locked) return 'The owner has locked this role. Only they can change it.';
    if (!manager) return 'Requires the “Manage roles” permission.';
    return 'You can only edit roles you hold or that rank below your highest role.';
  }

  const open = (role: RoleFieldsFragment | null, only = false) => editor.open(role, only);


  async function remove(role: RoleFieldsFragment) {
    try {
      await gql(DELETE_ROLE, { id: role.id });
      refreshRoleColors();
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

  // The switch shows what the API last said, so a lock that failed never looks set.
  let locking = $state(false);
  async function setLocked(role: RoleFieldsFragment, locked: boolean) {
    if (locking) return;
    locking = true;
    try {
      await gql(SET_ROLE_LOCKED, { id: role.id, locked });
      notify(locked ? `${iso(role.name)} locked. Only you can change it now.` : `${iso(role.name)} unlocked.`);
      await load();
    } catch (err) {
      fail(err);
    } finally {
      locking = false;
    }
  }

  // "Emotes 3/3 · Users 1/3": the groups a role touches, instead of a wall of names.
  const summary = (keys: string[]) => summarize(keys, groupsFor(permissions));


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
                  {#if r.locked}<span class="inv" title="Only the owner can change it"><Icon name="lock" size={13} />Locked</span>{/if}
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
      <RolePanel {r} {held} permissionCount={permissions.length} {allowGroups} {denyGroups} {mayLimits} {mayHolders} {panelLimits} {panelLimitsFailed} {holders}
        editLimitsOnly={limitsOnlyFor(r)} why={why(r)} onclose={unpick} onedit={(only) => open(r, only)} onremove={() => remove(r)} {locking} onlock={(on) => setLocked(r, on)} />
    {/if}
  {/snippet}
</Split>

<RoleEditor bind:this={editor} {permissions} {mayLimits} onsaved={saved} />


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
  .cdot { display: inline-block; flex: none; width: 10px; height: 10px; border-radius: 50%; margin-left: 6px; }
  .inv { display: inline-flex; align-items: center; gap: 4px; }
  .inv :global(svg) { color: var(--dim); }
</style>
