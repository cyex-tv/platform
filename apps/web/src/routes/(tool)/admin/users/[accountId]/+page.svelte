<script lang="ts">
  // One account as staff see it, the Inspector shape of the public profile: the person in the
  // panel on the right (above the content under 1100px), the groups as tabs (?s=): overview (the default, the account at a glance), moderation (restrictions, staff notes,
  // sessions), roles, cosmetics (grants, "all cosmetics", and how each item is attached), billing (orders, subscriptions),
  // content (uploads, sets, reports about and by them) and activity (the audit log). Each part
  // shows only what your permissions allow, and a failure in one part never takes the others down.
  import { page } from '$app/state';
  import { ApiError, gql } from '$lib/api';
  import type { AdminAccountQuery, RoleFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT, ADMIN_ACCOUNT, ALL_ROLES, ASSIGN_ROLE, UNASSIGN_ROLE, USER_DETAILS } from '$lib/queries';
  import Restrictions, { type Status } from '$lib/admin/Restrictions.svelte';
  import StaffNotes from '$lib/admin/StaffNotes.svelte';
  import AccountPermissions from '$lib/admin/AccountPermissions.svelte';
  import AccountSessions from '$lib/admin/AccountSessions.svelte';
  import AccountBilling from '$lib/admin/AccountBilling.svelte';
  import AccountSetsPanel from '$lib/admin/AccountSetsPanel.svelte';
  import AccountEditorsPanel from '$lib/admin/AccountEditorsPanel.svelte';
  import AccountKarma from '$lib/admin/AccountKarma.svelte';
  import AccountOverview from '$lib/admin/AccountOverview.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Split from '$lib/admin/ui/Split.svelte';
  import Box from '$lib/admin/ui/Box.svelte';
  import { withParam } from '$lib/admin/ui/pick';
  import { arrowNav } from '$lib/shell/rail';
  import { permissionLabel } from '$lib/admin/permissions';
  import Avatar from '$lib/components/Avatar.svelte';
  import Name from '$lib/components/Name.svelte';
  import State from '$lib/components/State.svelte';
  import { count, date, iso } from '$lib/format';
  import AccountActivity from '$lib/admin/AccountActivity.svelte';
  import AccountReports from '$lib/admin/AccountReports.svelte';
  import AccountUploads from '$lib/admin/AccountUploads.svelte';
  import UserCosmetics from '$lib/admin/UserCosmetics.svelte';
  import AccountEntitlements from '$lib/admin/AccountEntitlements.svelte';
  import AllCosmeticsFlag from '$lib/admin/AllCosmeticsFlag.svelte';
  import InstantApprovalFlag from '$lib/admin/InstantApprovalFlag.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { lookFor, NO_LOOK, type Look } from '$lib/cosmetics/store.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { platformName } from '$lib/shell/account';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can, session } from '$lib/tool/session.svelte';

  type Account = NonNullable<AdminAccountQuery['adminAccount']>;
  type Loaded = { account: Account | null; status: Status | null; roles: RoleFieldsFragment[] };

  const canStatus = ['users.view', 'users.restrict', 'users.restrict_uploads', 'users.restrict_tickets', 'users.block'].some(can);
  const manageRoles = can('roles.manage') || can('roles.assign');
  const canRoles = manageRoles || can('users.view');
  const canUploads = ['users.view', 'emotes.review', 'emotes.review_personal', 'emotes.takedown', 'emotes.edit_any', 'emotes.delete_any', 'emotes.flags'].some(can);
  const canEditors = can('editors.manage_any');
  const canReports = can('emotes.review') || can('emotes.takedown');

  let status = $state<Loaded['status']>(null);
  let roles = $state<RoleFieldsFragment[]>([]);
  let allRoles = $state<RoleFieldsFragment[]>([]);
  let pick = $state('');
  let look = $state<Look>(NO_LOOK);
  // Bumped when the all-cosmetics flag changes, so the lists beside it are read again.
  let attached = $state(0);

  // Roles you may give that they don't have yet (the API says which you may give).
  const assignable = $derived(allRoles.filter((r) => r.assignable && !roles.some((x) => x.id === r.id)));

  const L = loader<Loaded>(async ({ fetch }) => {
    const id = page.params.accountId ?? '';
    status = null;
    roles = [];
    look = NO_LOOK;
    let account: Account | null = null;
    try {
      if (canStatus) {
        account = (await gql(ADMIN_ACCOUNT, { accountId: id }, fetch)).adminAccount;
      } else {
        // Without users.view only the public summary is known.
        const a = (await gql(ACCOUNT, { id }, fetch)).account;
        account = a ? { id: a.id, displayName: a.displayName, avatar: a.avatar, createdAt: '', uploadsBlocked: false, ticketsBlocked: false, blocked: false, uploadsBlockedUntil: null, ticketsBlockedUntil: null, blockedUntil: null, identities: [] } : null;
      }
    } catch (e) {
      if (e instanceof ApiError && e.code === 'not_found') return { account: null, status: null, roles: [] };
      throw e;
    }
    if (!account) return { account: null, status: null, roles: [] };
    const d = await gql(USER_DETAILS, { accountId: id, status: false, roles: canRoles }, fetch);
    if (manageRoles && allRoles.length === 0) allRoles = (await gql(ALL_ROLES, {}, fetch)).roles;
    status = canStatus
      ? { uploadsBlocked: account.uploadsBlocked, ticketsBlocked: account.ticketsBlocked, blocked: account.blocked,
          uploadsBlockedUntil: account.uploadsBlockedUntil, ticketsBlockedUntil: account.ticketsBlockedUntil, blockedUntil: account.blockedUntil }
      : null;
    roles = d.accountRoles ?? [];
    pick = assignable[0]?.id ?? '';
    const first = account.identities[0];
    if (first) lookFor(first.platform, first.platformUserId).then((l) => page.params.accountId === id && (look = l));
    return { account, status, roles };
  });

  async function assign() {
    const id = L.data?.account?.id;
    if (!id || !pick) return;
    try {
      await gql(ASSIGN_ROLE, { accountId: id, roleId: pick });
      const role = allRoles.find((r) => r.id === pick);
      if (role) roles = [...roles, role];
      pick = assignable[0]?.id ?? '';
      notify(`${role ? iso(role.name) : 'Role'} assigned.`);
    } catch (e) {
      fail(e);
    }
  }

  async function unassign(role: RoleFieldsFragment) {
    const id = L.data?.account?.id;
    if (!id) return;
    try {
      await gql(UNASSIGN_ROLE, { accountId: id, roleId: role.id });
      roles = roles.filter((r) => r.id !== role.id);
      pick = assignable[0]?.id ?? '';
      notify(`${iso(role.name)} removed.`);
    } catch (e) {
      fail(e);
    }
  }

  const me = $derived(session.me?.id);
  const canNotes = can('users.notes');
  const canSessions = can('users.sessions');
  const canKarma = can('users.karma');
  // The staff "Instant approval" flag (ADR 0041, amendment 2): set with uploads.grant_instant, read by karma readers too.
  const canInstant = canKarma || can('uploads.grant_instant');
  let karmaKey = $state(0);
  // "All cosmetics": changed with cosmetics.grant_all, read by it or by what reads ownership.
  const canAllCosmetics = can('cosmetics.grant_all') || can('cosmetics.grant') || can('entitlements.view');
  const canBilling = can('billing.view') || can('shop.orders');
  const canGraph = can('entitlements.view') || can('cosmetics.grant');
  // Sessions end when the account is blocked: ask again after a change.
  const sessionKey = $derived(status ? `${status.blocked}` : '');

  // The groups this viewer has something in: the tabs (?s=), the first one when none is asked for.
  const groups = $derived(
    [
      { id: 'overview', label: 'Overview', icon: 'circle-user' as const, show: true },
      { id: 'moderation', label: 'Moderation', icon: 'shield' as const, show: !!status || canNotes || canSessions || canInstant },
      { id: 'roles', label: 'Roles', icon: 'key' as const, show: canRoles },
      { id: 'cosmetics', label: 'Cosmetics', icon: 'brush' as const, show: canGraph || canAllCosmetics },
      { id: 'billing', label: 'Billing', icon: 'shopping-bag' as const, show: canBilling },
      { id: 'content', label: 'Content', icon: 'folder' as const, show: canUploads || canReports || canEditors },
      { id: 'activity', label: 'Activity', icon: 'activity' as const, show: can('audit.view') },
    ].filter((g) => g.show),
  );
  const section = $derived(groups.find((g) => g.id === page.url.searchParams.get('s'))?.id ?? groups[0]?.id);
  const tabHref = (id: string) => withParam(page.url, 's', id === groups[0]?.id ? null : id);
</script>

<svelte:head><title>{L.data?.account?.displayName ?? 'Account'} - Admin - cyex.tv</title></svelte:head>

<LoadGate source={L} label="Loading account…">
{#snippet children(loaded)}
{@const account = loaded.account}
{#if !account}
  <State level={1} title="Account not found.">It may have been deleted, or the link may be invalid.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin/users">Back to users</a>{/snippet}
  </State>
{:else}
  {@const self = account.id === me}
  <Split label="Account" open={true} stack="top" onclose={() => {}}>
    {#snippet panel()}
      <div class="adm-ip-head"><span class="adm-label">Account</span></div>
      <div class="adm-ip-body">
        <section class="adm-sec who">
          <Avatar src={account.avatar} name={account.displayName} size={64} tone="tool" />
          <h2 class="adm-name"><PaintedName name={account.displayName} paint={look.paint} badge={look.badge} accountId={account.id} badgeSize={20} /></h2>
          <ul class="adm-flags">
            {#if status?.blocked}<li class="warn"><Icon name="ban" size={13} />Blocked</li>{:else}
              {#if status?.uploadsBlocked}<li class="warn"><Icon name="upload" size={13} />Uploads restricted</li>{/if}
              {#if status?.ticketsBlocked}<li class="warn"><Icon name="flag" size={13} />Reports restricted</li>{/if}
              {#if status && !status.uploadsBlocked && !status.ticketsBlocked}<li class="ok"><Icon name="check" size={13} />Active</li>{/if}
            {/if}
            {#each roles as r (r.id)}<li class="on"><Icon name="shield" size={13} /><Name value={r.name} /></li>{/each}
          </ul>
        </section>
        <section class="adm-sec">
          <h3 class="adm-label">Details</h3>
          <dl class="adm-kv">
            {#if account.createdAt}<dt>Joined</dt><dd class="mono">{date(account.createdAt)}</dd>{/if}
            {#each account.identities as i (i.platform + i.platformUserId)}
              <dt>{platformName(i.platform)}</dt>
              <dd class="ident">
                <a href="/channels/{i.platform.toLowerCase()}/{encodeURIComponent(i.login)}"><bdi>{i.displayName}</bdi></a>
                <span class="mid">{i.platformUserId}</span>
              </dd>
            {/each}
            <dt>Account ID</dt><dd class="mono">{account.id}</dd>
          </dl>
        </section>
        <section class="adm-sec">
          <h3 class="adm-label">Links</h3>
          <ul class="links">
            <li><a href="/users/{encodeURIComponent(account.id)}"><Icon name="circle-user" size={15} />Public profile<Icon name="arrow-up-right" size={13} /></a></li>
            {#if canGraph}<li><a href="/admin/entitlements?account={encodeURIComponent(account.id)}"><Icon name="network" size={15} />Entitlement graph<Icon name="arrow-up-right" size={13} /></a></li>{/if}
            {#if can('audit.view')}<li><a href="/admin/audit?kind=account&id={encodeURIComponent(account.id)}"><Icon name="scroll" size={15} />Audit log<Icon name="arrow-up-right" size={13} /></a></li>{/if}
          </ul>
        </section>
      </div>
    {/snippet}

    <Bar title={account.displayName} name back={{ href: '/admin/users', label: 'Users' }} count={account.createdAt ? `Joined ${date(account.createdAt)}` : null}>
      {#snippet tools()}
        {#if groups.length > 1}
          <nav class="tabs" aria-label="Sections" use:arrowNav={'horizontal'}>
            {#each groups as g (g.id)}
              <a href={tabHref(g.id)} aria-current={g.id === section ? 'page' : undefined} data-sveltekit-noscroll data-sveltekit-keepfocus><Icon name={g.icon} size={15} /><span class="tl" data-t={g.label}>{g.label}</span></a>
            {/each}
          </nav>
        {/if}
      {/snippet}
    </Bar>

    <div class="stack">
      {#if section === 'overview'}
        <AccountOverview accountId={account.id} createdAt={account.createdAt} identities={account.identities} {status} {roles}
          href={tabHref} tabs={groups.map((g) => g.id)} can={{ uploads: canUploads, reports: canReports, notes: canNotes, sessions: canSessions, karma: canKarma }} />
      {:else if section === 'moderation'}
        {#if status}<Restrictions accountId={account.id} bind:status {self} />{/if}
        {#if canKarma}{#key karmaKey}<AccountKarma accountId={account.id} />{/key}{/if}
        {#if canInstant}<InstantApprovalFlag accountId={account.id} onchange={() => (karmaKey += 1)} />{/if}
        <div class="cols">
          {#if canNotes}<StaffNotes accountId={account.id} />{/if}
          {#if canSessions}<AccountSessions accountId={account.id} refresh={sessionKey} />{/if}
        </div>
      {:else if section === 'roles'}
        {#if canRoles}
          <Box title="Roles" count={count(roles.length)}>
            {#each roles as r (r.id)}
              <div class="adm-lv rl">
                <span class="l"><strong class="rn"><Name value={r.name} /></strong><small>{#if r.invisible}<Icon name="eye-off" size={12} />{'Invisible · '}{/if}{r.builtIn === 'ROOT' ? 'Every permission' : r.permissions.map(permissionLabel).join(', ') || 'No permissions'}{#if r.denies.length}{' · '}<span class="dn">Denies {r.denies.map(permissionLabel).join(', ')}</span>{/if}</small></span>
                <div class="v">{#if manageRoles && r.assignable}<button class="ui-btn ghost small" type="button" onclick={() => unassign(r)}>Remove</button>{/if}</div>
              </div>
            {:else}
              <p class="box-none">No roles assigned.</p>
            {/each}
            {#if manageRoles && assignable.length}
              <div class="adm-lv rl">
                <span class="l">Assign role</span>
                <div class="v give">
                  <select class="ui-input" bind:value={pick} aria-label="Role to assign">
                    {#each assignable as r}<option value={r.id}>{iso(r.name)}</option>{/each}
                  </select>
                  <button class="ui-btn secondary small" type="button" onclick={assign}>Assign role</button>
                </div>
              </div>
            {/if}
          </Box>
          <AccountPermissions accountId={account.id} refresh={roles.map((r) => r.id).join()} />
        {/if}
      {:else if section === 'cosmetics'}
        {#if canAllCosmetics}<AllCosmeticsFlag accountId={account.id} canChange={can('cosmetics.grant_all')} onchange={() => (attached += 1)} />{/if}
        {#if can('cosmetics.grant')}{#key attached}<UserCosmetics account={account} />{/key}{/if}
        {#if canGraph}
          <Box title="How each is attached">
            {#key attached}<AccountEntitlements accountId={account.id} />{/key}
          </Box>
        {/if}
      {:else if section === 'billing'}
        <AccountBilling accountId={account.id} />
      {:else if section === 'content'}
        <div class="cols">
          {#if canUploads}<AccountUploads accountId={account.id} />{/if}
          <AccountSetsPanel accountId={account.id} />
        </div>
        {#if canEditors}<AccountEditorsPanel accountId={account.id} name={account.displayName} />{/if}
        {#if canReports}<AccountReports accountId={account.id} />{/if}
      {:else if section === 'activity'}
        <AccountActivity accountId={account.id} />
      {/if}
    </div>
  </Split>
{/if}
{/snippet}
</LoadGate>

<style>
  .stack { display: grid; gap: 8px; min-width: 0; }
  .cols { display: grid; gap: 8px; align-items: start; min-width: 0; }
  @media (min-width: 2200px) { .cols { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 24px; } }
  .cols:empty { display: none; }

  /* The person, in the panel. */
  .who { justify-items: start; }
  .ident { display: grid; justify-items: end; }
  .ident a { display: inline-flex; align-items: center; min-height: 22px; }
  .mid { font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; color: var(--muted); word-break: break-all; }
  .links { list-style: none; margin: 0; padding: 0; }
  .links li + li { border-top: 1px solid var(--border); }
  .links a { display: flex; align-items: center; gap: 10px; min-height: 40px; font-size: var(--t-small); font-weight: 600; color: var(--text); text-decoration: none; }
  .links a > :global(svg:first-child) { color: var(--accent-text); }
  .links a > :global(svg:last-child) { margin-left: auto; color: var(--dim); }
  @media (hover: hover) and (pointer: fine) { .links a:hover { color: var(--accent-text); } }

  /* The tabs: bold words with an accent icon for the current one, no bar or fill. */
  .tabs { display: flex; gap: 4px; overflow-x: auto; scrollbar-width: none; margin: 0 -10px; }
  .tabs a { flex: none; display: inline-flex; align-items: center; gap: 7px; height: 40px; padding: 0 10px; color: var(--muted);
    font-size: var(--t-ui); font-weight: 500; white-space: nowrap; text-decoration: none; transition: color var(--fast); }
  .tabs a :global(svg) { color: var(--dim); }
  .tabs a[aria-current='page'] { color: var(--text); font-weight: 700; }
  .tabs a[aria-current='page'] :global(svg) { color: var(--accent-text); }
  .tabs a:focus-visible { outline-offset: -2px; }
  .tl { display: inline-grid; }
  .tl::after { content: attr(data-t); font-weight: 700; height: 0; overflow: hidden; visibility: hidden; user-select: none; }
  @media (hover: hover) and (pointer: fine) { .tabs a:hover { color: var(--text); } }
  @media (hover: none) and (pointer: coarse) { .tabs a { height: 44px; } }

  .rl { grid-template-columns: minmax(0, 1fr) auto; }
  .rl .v { justify-content: flex-end; }
  .dn { color: var(--red); }
  .rl small :global(svg) { display: inline-block; vertical-align: -2px; margin-right: 3px; }
  .rn { font-size: var(--t-small); color: var(--text); }
  .give { flex-wrap: nowrap; }
  .give select { flex: 1; min-width: 0; max-width: 260px; background: var(--bg); }
</style>
