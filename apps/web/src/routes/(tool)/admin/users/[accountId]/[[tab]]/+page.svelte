<script lang="ts">
  // One account as staff see it, the Inspector shape of the public profile: a compact head that stays
  // at the top while the page scrolls (avatar, name, standing, then the tabs), the person's details in
  // the panel on the right (after the content under 1100px). The tabs (paths: /admin/users/<id>/<tab>): overview (the default, the
  // account at a glance), moderation (restrictions, staff-made API tokens, staff notes, sessions), access (roles, cosmetics:
  // grants, "all cosmetics" and how each item is attached; the old ?s=roles and ?s=cosmetics (and /roles, /cosmetics) redirect to it
  // at that part), billing (orders, subscriptions, payments and gifts; only with billing.view or
  // shop.orders), content (uploads, sets, reports about and by them) and activity (the audit log). Each part
  // shows only what your permissions allow, and a failure in one part never takes the others down.
  import { tick } from 'svelte';
  import { page } from '$app/state';
  import { ApiError, gql } from '$lib/api';
  import type { AdminAccountQuery, RoleFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT, ADMIN_ACCOUNT, ALL_ROLES, ASSIGN_ROLE, UNASSIGN_ROLE, USER_DETAILS } from '$lib/queries';
  import Restrictions, { type Status } from '$lib/admin/Restrictions.svelte';
  import StaffNotes from '$lib/admin/StaffNotes.svelte';
  import AccountPermissions from '$lib/admin/AccountPermissions.svelte';
  import AccountApiTokens from '$lib/admin/AccountApiTokens.svelte';
  import AccountSessions from '$lib/admin/AccountSessions.svelte';
  import AccountBilling from '$lib/admin/AccountBilling.svelte';
  import AccountSetsPanel from '$lib/admin/AccountSetsPanel.svelte';
  import AccountEditorsPanel from '$lib/admin/AccountEditorsPanel.svelte';
  import AccountKarma from '$lib/admin/AccountKarma.svelte';
  import AccountAvatar from '$lib/admin/AccountAvatar.svelte';
  import AccountOfflineScreen from '$lib/admin/AccountOfflineScreen.svelte';
  import BlockedPictures from '$lib/admin/BlockedPictures.svelte';
  import AccountOverview from '$lib/admin/AccountOverview.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { accessParts, adminTabOfPath, canonicalAdminUser, knownSections, resolveSection, userTabs, type UserParts } from '$lib/admin/user-tabs';
  import Split from '$lib/admin/ui/Split.svelte';
  import Box from '$lib/admin/ui/Box.svelte';
  import { goto } from '$app/navigation';
  import { arrowNav } from '$lib/shell/rail';
  import { refreshRoleColors } from '$lib/profile/role-refresh';
  import { permissionLabel, TOKEN_PERMISSIONS } from '$lib/admin/permissions';
  import Avatar from '$lib/components/Avatar.svelte';
  import Name from '$lib/components/Name.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, date, iso } from '$lib/format';
  import AccountAddresses from '$lib/admin/AccountAddresses.svelte';
  import PossibleAlts from '$lib/admin/PossibleAlts.svelte';
  import ComposeMessage from '$lib/admin/messages/ComposeMessage.svelte';
  import SentMessages from '$lib/admin/messages/SentMessages.svelte';
  import RestrictedAddresses from '$lib/admin/RestrictedAddresses.svelte';
  import RestrictIpDialog from '$lib/admin/RestrictIpDialog.svelte';
  import AccountActivity from '$lib/admin/AccountActivity.svelte';
  import AccountReports from '$lib/admin/AccountReports.svelte';
  import AccountUploads from '$lib/admin/AccountUploads.svelte';
  import UserCosmetics from '$lib/admin/UserCosmetics.svelte';
  import AccountEntitlements from '$lib/admin/AccountEntitlements.svelte';
  import AllCosmeticsFlag from '$lib/admin/AllCosmeticsFlag.svelte';
  import InstantApprovalFlag from '$lib/admin/InstantApprovalFlag.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { lookFor, NO_LOOK, type Look } from '$lib/cosmetics/store.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { platformName } from '$lib/shell/account';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can, session } from '$lib/tool/session.svelte';

  type Account = NonNullable<AdminAccountQuery['adminAccount']>;
  type Loaded = { account: Account | null; status: Status | null; roles: RoleFieldsFragment[] };

  const canStatus = ['users.view', 'users.restrict', 'users.restrict_uploads', 'users.restrict_tickets', 'users.restrict_bug_reports', 'users.block'].some(can);
  const manageRoles = can('roles.manage') || can('roles.assign');
  const canRoles = manageRoles || can('users.view');
  const canUploads = ['users.view', 'emotes.review', 'emotes.review_personal', 'emotes.takedown', 'emotes.edit_any', 'emotes.delete_any', 'emotes.flags'].some(can);
  const canEditors = can('editors.manage_any');
  const canReports = can('emotes.review') || can('emotes.takedown');

  let status = $state<Loaded['status']>(null);
  let roles = $state<RoleFieldsFragment[]>([]);
  let allRoles = $state<RoleFieldsFragment[]>([]);
  // The role to give: none to start with (the first in the list is the most senior one).
  let pick = $state('');
  /** The role being given or taken away right now, by ID. */
  let roleBusy = $state<string | null>(null);
  let look = $state<Look>(NO_LOOK);
  // Bumped when the all-cosmetics flag changes, so the lists beside it are read again.
  let attached = $state(0);

  // Roles you may give that they don't have yet (the API says which you may give).
  // Nobody but an owner (who sees the top role on themselves) gives a role to their own account.
  const ownAccount = $derived(page.params.accountId === session.me?.id && !roles.some((r) => r.builtIn === 'ROOT'));
  const assignable = $derived(ownAccount ? [] : allRoles.filter((r) => r.assignable && !roles.some((x) => x.id === r.id)));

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
        account = a ? { id: a.id, displayName: a.displayName, avatar: a.avatar, createdAt: '', uploadsBlocked: false, ticketsBlocked: false, bugReportsBlocked: false, blocked: false, uploadsBlockedUntil: null, ticketsBlockedUntil: null, bugReportsBlockedUntil: null, blockedUntil: null, identities: [] } : null;
      }
    } catch (e) {
      if (e instanceof ApiError && e.code === 'not_found') return { account: null, status: null, roles: [] };
      throw e;
    }
    if (!account) return { account: null, status: null, roles: [] };
    const d = await gql(USER_DETAILS, { accountId: id, status: false, roles: canRoles }, fetch);
    if (manageRoles && allRoles.length === 0) allRoles = (await gql(ALL_ROLES, {}, fetch)).roles;
    status = canStatus
      ? { uploadsBlocked: account.uploadsBlocked, ticketsBlocked: account.ticketsBlocked, bugReportsBlocked: account.bugReportsBlocked, blocked: account.blocked,
          uploadsBlockedUntil: account.uploadsBlockedUntil, ticketsBlockedUntil: account.ticketsBlockedUntil, bugReportsBlockedUntil: account.bugReportsBlockedUntil, blockedUntil: account.blockedUntil }
      : null;
    roles = d.accountRoles ?? [];
    pick = '';
    const first = account.identities[0];
    if (first) lookFor(first.platform, first.platformUserId).then((l) => page.params.accountId === id && (look = l));
    return { account, status, roles };
  });

  const picked = $derived(assignable.find((r) => r.id === pick));
  async function assign() {
    const id = L.data?.account?.id;
    const role = picked;
    if (!id || !role || roleBusy) return;
    roleBusy = role.id;
    try {
      await gql(ASSIGN_ROLE, { accountId: id, roleId: role.id });
      refreshRoleColors();
      if (L.data?.account?.id === id) roles = [...roles, role];
      pick = '';
      notify(`${iso(role.name)} assigned.`);
    } catch (e) {
      fail(e);
    } finally {
      roleBusy = null;
    }
  }

  async function unassign(role: RoleFieldsFragment) {
    const id = L.data?.account?.id;
    if (!id || roleBusy) return;
    roleBusy = role.id;
    try {
      await gql(UNASSIGN_ROLE, { accountId: id, roleId: role.id });
      refreshRoleColors();
      if (L.data?.account?.id === id) roles = roles.filter((r) => r.id !== role.id);
      notify(`${iso(role.name)} removed.`);
    } catch (e) {
      fail(e);
    } finally {
      roleBusy = null;
    }
  }

  const me = $derived(session.me?.id);
  const canNotes = canAny('users.notes', 'users.notes_view', 'users.notes_add', 'users.notes_delete');
  const canSessions = can('users.sessions');
  const canAlts = can('users.linked_accounts');
  const canIps = can('users.restrict_ips');
  let ipDialog = $state<RestrictIpDialog>();
  // Bumped when an IP restriction is placed or lifted: both IP lists read again.
  let ipKey = $state(0);
  const canTokens = canAny(...TOKEN_PERMISSIONS);
  const canKarma = can('users.karma');
  const canMessage = can('users.message');
  const canMessages = can('users.messages_view');
  let compose = $state<ComposeMessage>();
  let messages = $state<SentMessages>();
  // The staff "Instant approval" flag (ADR 0041, amendment 2): set with uploads.grant_instant, read by karma readers too.
  const canInstant = canKarma || can('uploads.grant_instant');
  let karmaKey = $state(0);
  // "All cosmetics": changed with cosmetics.grant_all, read by it or by what reads ownership.
  const canAllCosmetics = can('cosmetics.grant_all') || can('cosmetics.grant') || can('entitlements.view');
  const canBilling = can('billing.view') || can('shop.orders');
  const canAvatar = can('users.view') || can('avatars.remove') || can('avatars.restrict');
  const canRemoveAvatar = can('avatars.remove');
  const canOffline = can('users.view') || can('offline_screens.remove') || can('offline_screens.restrict');
  const canRemoveOffline = can('offline_screens.remove');
  const canGraph = can('entitlements.view') || can('cosmetics.grant');
  // Sessions end when the account is blocked: ask again after a change.
  const sessionKey = $derived(status ? `${status.blocked}` : '');

  // The tabs this viewer has something in, the first one when none is asked for. Roles and
  // cosmetics are parts of one tab, Access; their old addresses still open it there. Billing is its
  // own tab, there only with billing.view or shop.orders (the API checks the same).
  const parts = $derived<UserParts>({
    moderation: !!status || canNotes || canSessions || canAlts || canIps || canTokens || canInstant || canAvatar || canOffline || canMessages,
    roles: canRoles,
    cosmetics: canGraph || canAllCosmetics,
    billing: canBilling,
    content: canUploads || canReports || canEditors,
    activity: can('audit.view'),
  });
  const groups = $derived(userTabs(parts));
  const access = $derived(accessParts(parts));
  const asked = $derived(resolveSection(adminTabOfPath(page.url.pathname), parts));
  const section = $derived(asked.tab);
  // Each tab is a path under the account (the first one is the bare address); other parameters stay.
  const base = $derived(page.url.pathname.split('/').slice(0, 4).join('/'));
  const tabHref = (id: string) => `${base}${id === groups[0]?.id ? '' : `/${id}`}${page.url.search}`;
  const partHref = (id: string) => `${base}/access${page.url.search}#${id}`;
  // The load redirects an old ?s= address or a part path on a fresh load; following one inside the app
  // doesn't run it again, so the address is put right here.
  $effect(() => {
    const to = canonicalAdminUser(page.url);
    if (to) void goto(to, { replaceState: true, noScroll: true, keepFocus: true });
  });

  // An old part address (?s=roles) or a part link: bring that part under the head. The parts above
  // it load on their own and grow, so it is brought back until the page settles or the person scrolls.
  let stack = $state<HTMLElement>();
  $effect(() => {
    const hash = page.url.hash.slice(1);
    const part = asked.part ?? (section === 'access' && (access as string[]).includes(hash) ? hash : null);
    const root = stack;
    if (!part || !root || !L.data?.account) return;
    const go = () => document.getElementById(part)?.scrollIntoView({ block: 'start' });
    void tick().then(go);
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(go);
    ro.observe(root);
    const stop = () => ro.disconnect();
    const timer = setTimeout(stop, 2500);
    const events = ['wheel', 'touchstart', 'keydown', 'pointerdown'] as const;
    for (const e of events) window.addEventListener(e, stop, { once: true, passive: true });
    return () => {
      clearTimeout(timer);
      stop();
      for (const e of events) window.removeEventListener(e, stop);
    };
  });

  // The tab row scrolls sideways on a phone: keep the current tab in view. Only the row moves.
  let tabRow = $state<HTMLElement>();
  $effect(() => {
    void section;
    const row = tabRow;
    const a = row?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!row || !a || row.scrollWidth <= row.clientWidth) return;
    const left = a.offsetLeft - row.offsetLeft;
    if (left < row.scrollLeft || left + a.offsetWidth > row.scrollLeft + row.clientWidth) row.scrollLeft = Math.max(0, left - 16);
  });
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
  <Split label="Account" open={true} stack="bottom" onclose={() => {}}>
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
              {#if status?.bugReportsBlocked}<li class="warn"><Icon name="bug" size={13} />Bug reports restricted</li>{/if}
              {#if status && !status.uploadsBlocked && !status.ticketsBlocked && !status.bugReportsBlocked}<li class="ok"><Icon name="check" size={13} />Active</li>{/if}
            {/if}
            {#each roles as r (r.id)}<li class="on role"><Icon name="shield" size={13} /><Name class="rn" value={r.name} title={clean(r.name)} /></li>{/each}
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

    <a class="back" href="/admin/users"><Icon name="arrow-left" size={14} />Users</a>
    <header class="uh">
      <div class="id">
        <Avatar src={account.avatar} name={account.displayName} size={32} tone="tool" />
        <h1><bdi>{account.displayName}</bdi></h1>
        <ul class="adm-flags">
          {#if status?.blocked}<li class="warn"><Icon name="ban" size={13} />Blocked</li>{:else}
            {#if status?.uploadsBlocked}<li class="warn"><Icon name="upload" size={13} />Uploads restricted</li>{/if}
            {#if status?.ticketsBlocked}<li class="warn"><Icon name="flag" size={13} />Reports restricted</li>{/if}
            {#if status?.bugReportsBlocked}<li class="warn"><Icon name="bug" size={13} />Bug reports restricted</li>{/if}
            {#if status && !status.uploadsBlocked && !status.ticketsBlocked && !status.bugReportsBlocked}<li class="ok"><Icon name="check" size={13} />Active</li>{/if}
          {/if}
          {#each roles.slice(0, 2) as r (r.id)}<li class="on role"><Icon name="shield" size={13} /><Name class="rn" value={r.name} title={clean(r.name)} /></li>{/each}
          {#if roles.length > 2}<li>+{count(roles.length - 2)}</li>{/if}
          {#if account.createdAt}<li class="since">Joined {date(account.createdAt)}</li>{/if}
        </ul>
        {#if canMessage}
          <button class="ui-btn secondary small message" type="button" onclick={() => compose?.open([{ id: account.id, name: account.displayName, avatar: account.avatar ?? null }])}>Message</button>
        {/if}
      </div>
      {#if groups.length > 1}
        <nav class="tabs" aria-label="Sections" use:arrowNav={'horizontal'} bind:this={tabRow}>
          {#each groups as g (g.id)}
            <a href={tabHref(g.id)} aria-current={g.id === section ? 'page' : undefined} data-sveltekit-noscroll data-sveltekit-keepfocus><Icon name={g.icon} size={15} /><span class="tl" data-t={g.label}>{g.label}</span></a>
          {/each}
        </nav>
      {/if}
    </header>

    <div class="stack" bind:this={stack}>
      {#if section === 'overview'}
        <AccountOverview accountId={account.id} createdAt={account.createdAt} identities={account.identities} {status} {roles}
          href={tabHref} tabs={knownSections(parts)} can={{ uploads: canUploads, reports: canReports, notes: canNotes, sessions: canSessions, karma: canKarma }} />
      {:else if section === 'moderation'}
        {#if status}<Restrictions accountId={account.id} bind:status {self} />{/if}
        {#if canAlts}<PossibleAlts accountId={account.id} />{/if}
        {#if canAlts || canIps}<AccountAddresses accountId={account.id} refresh={ipKey} onrestrict={canIps ? (a, n) => ipDialog?.open(a, n) : undefined} />{/if}
        {#if canIps}
          <RestrictedAddresses refresh={ipKey} onrestrict={() => ipDialog?.open()} onlifted={() => (ipKey += 1)} />
          <RestrictIpDialog bind:this={ipDialog} onplaced={() => (ipKey += 1)} />
        {/if}
        {#if canAvatar}<AccountAvatar accountId={account.id} name={account.displayName} {self} />{/if}
        {#if canOffline}<AccountOfflineScreen accountId={account.id} name={account.displayName} {self} />{/if}
        {#if canRemoveAvatar}<BlockedPictures />{/if}
        {#if canRemoveOffline}<BlockedPictures kind="screens" />{/if}
        {#if canKarma}{#key karmaKey}<AccountKarma accountId={account.id} />{/key}{/if}
        {#if canInstant}<InstantApprovalFlag accountId={account.id} onchange={() => (karmaKey += 1)} />{/if}
        {#if canTokens}<AccountApiTokens accountId={account.id} refresh={sessionKey} />{/if}
        {#if canMessages}
          <Box title="Messages sent to them">
            {#key account.id}<SentMessages bind:this={messages} accountId={account.id} />{/key}
          </Box>
        {/if}
        <div class="cols">
          {#if canNotes}<StaffNotes accountId={account.id} />{/if}
          {#if canSessions}<AccountSessions accountId={account.id} refresh={sessionKey} />{/if}
        </div>
      {:else if section === 'access'}
        {#if access.length > 1}
          <nav class="parts" aria-label="Access">
            {#each access as p (p)}<a href={partHref(p)} data-sveltekit-noscroll>{p === 'roles' ? 'Roles' : 'Cosmetics'}</a>{/each}
          </nav>
        {/if}
        <div class="part" id="roles">
        {#if canRoles}
          <Box title="Roles" count={count(roles.length)}>
            {#each roles as r (r.id)}
              <div class="adm-lv rl">
                <span class="l"><strong class="rn"><Name value={r.name} /></strong><small>{#if r.invisible}<Icon name="eye-off" size={12} />{'Invisible · '}{/if}{r.builtIn === 'ROOT' ? 'Every permission' : r.permissions.map(permissionLabel).join(', ') || 'No permissions'}{#if r.denies.length}{' · '}<span class="dn">Denies {r.denies.map(permissionLabel).join(', ')}</span>{/if}</small></span>
                <div class="v">{#if manageRoles && r.assignable}<Confirm small label="Remove" name={clean(r.name)} confirm="Click again to remove" busy={roleBusy !== null} onconfirm={() => unassign(r)} />{/if}</div>
              </div>
            {:else}
              <p class="box-none">No roles assigned.</p>
            {/each}
            {#if manageRoles && assignable.length}
              <div class="adm-lv rl">
                <span class="l">Assign role</span>
                <div class="v give">
                  <select class="ui-input" bind:value={pick} aria-label="Role to assign" disabled={roleBusy !== null}>
                    <option value="">Pick a role</option>
                    {#each assignable as r}<option value={r.id}>{iso(r.name)}</option>{/each}
                  </select>
                  <Confirm tone="plain" wide label="Assign role" confirm="Click again: {iso(picked?.name)} for {iso(account.displayName)}" onconfirm={assign}>
                    {#snippet trigger(props)}
                      <button class="ui-btn secondary small" type="button" {...props} disabled={!picked || roleBusy !== null}>{roleBusy === pick && pick ? 'Assigning…' : 'Assign role'}</button>
                    {/snippet}
                  </Confirm>
                </div>
              </div>
            {/if}
          </Box>
          <AccountPermissions accountId={account.id} refresh={roles.map((r) => r.id).join()} />
        {/if}
        </div>
        <div class="part" id="cosmetics">
        {#if canAllCosmetics}<AllCosmeticsFlag accountId={account.id} canChange={can('cosmetics.grant_all')} onchange={() => (attached += 1)} />{/if}
        {#if can('cosmetics.grant')}{#key attached}<UserCosmetics account={account} />{/key}{/if}
        {#if canGraph}
          <Box title="How each is attached">
            {#key attached}<AccountEntitlements accountId={account.id} />{/key}
          </Box>
        {/if}
        </div>
      {:else if section === 'billing' && canBilling}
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
  {#if canMessage}
    {#key account.id}<ComposeMessage bind:this={compose} onsent={(m, ids) => ids.includes(account.id) && messages?.add(m)} />{/key}
  {/if}
{/if}
{/snippet}
</LoadGate>

<style>
  /* Pulled up one pixel: a first section's own hairline lands on the head's, so there is one line, not two. */
  .stack { display: grid; gap: 8px; min-width: 0; margin-top: -1px; }
  .cols { display: grid; gap: 8px; align-items: start; min-width: 0; }
  @media (min-width: 2200px) { .cols { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 24px; } }
  .cols:empty { display: none; }

  /* The person, in the panel. */
  .who { justify-items: start; }
  /* A long role name is cut with an ellipsis (its title has all of it), so the page never scrolls sideways. */
  .adm-flags li.role { min-width: 0; max-width: 100%; }
  .adm-flags li.role :global(.rn) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ident { display: grid; justify-items: end; }
  .ident a { display: inline-flex; align-items: center; min-height: 22px; }
  .mid { font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; color: var(--muted); word-break: break-all; }
  .links { list-style: none; margin: 0; padding: 0; }
  .links li + li { border-top: 1px solid var(--border); }
  .links a { display: flex; align-items: center; gap: 10px; min-height: 40px; font-size: var(--t-small); font-weight: 600; color: var(--text); text-decoration: none; }
  .links a > :global(svg:first-child) { color: var(--accent-text); }
  .links a > :global(svg:last-child) { margin-left: auto; color: var(--dim); }
  @media (hover: hover) { .links a:hover { color: var(--accent-text); } }

  /* The head: a back link that scrolls away, then the account and the tabs, stuck under the site header. */
  .back { display: inline-flex; align-items: center; gap: 6px; width: fit-content; min-height: 28px; font-size: var(--t-small); font-weight: 600; color: var(--muted); text-decoration: none; }
  @media (hover: hover) { .back:hover { color: var(--text); } }
  .back:active { opacity: .6; }
  .uh { --id-h: 40px; position: sticky; top: var(--adm-top, var(--top-h)); z-index: 2; display: grid; grid-template-columns: minmax(0, 1fr); gap: 2px; padding-top: 6px;
    background: var(--bg); border-bottom: 1px solid var(--border); }
  .id { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; min-width: 0; min-height: var(--id-h); }
  .id h1 { min-width: 0; font-size: var(--t-page); line-height: 1.25; letter-spacing: -.02em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .id .since { font-family: var(--font-mono); color: var(--muted); }
  .message { flex: none; margin-left: auto; }
  /* A finger's button is 44px: the row holds it. */
  :global(html[data-input='touch']) .uh { --id-h: 44px; }
  /* Phones: the name at the size of a row, so the head stays two short lines. */
  @media (max-width: 639.98px) { .id h1 { font-size: var(--t-ui); letter-spacing: 0; } .id .since { display: none; } }
  /* Narrow or short windows already keep the site header and the admin bar: only the tabs stay, the account line slides under the bar. */
  @media (max-width: 899.98px), (max-height: 599.98px) {
    .uh { top: calc(var(--adm-top, var(--top-h)) - var(--id-h) - 8px); }
    .id { flex-wrap: nowrap; height: var(--id-h); overflow: hidden; }
    .id .adm-flags { flex-wrap: nowrap; overflow: hidden; }
  }

  /* The tabs: bold words with an accent icon for the current one, no bar or fill; the row scrolls sideways when it must. */
  .tabs { display: flex; gap: 4px; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; margin: 0 -10px; }
  .tabs::-webkit-scrollbar { display: none; }
  .tabs a { flex: none; display: inline-flex; align-items: center; gap: 8px; height: 40px; padding: 0 10px; color: var(--muted);
    font-size: var(--t-ui); font-weight: 500; white-space: nowrap; text-decoration: none; transition: color var(--fast); }
  .tabs a :global(svg) { color: var(--dim); }
  .tabs a[aria-current='page'] { color: var(--text); font-weight: 700; }
  .tabs a[aria-current='page'] :global(svg) { color: var(--accent-text); }
  .tabs a:focus-visible { outline-offset: -2px; }
  .tabs a:active { opacity: .6; transition: none; }
  .tl { display: inline-grid; }
  .tl::after { content: attr(data-t); font-weight: 700; height: 0; overflow: hidden; visibility: hidden; user-select: none; }
  @media (hover: hover) { .tabs a:hover { color: var(--text); } }
  :global(html[data-input='touch']) .tabs a { height: 44px; }
  /* A phone: words only, so more tabs show before the row has to scroll. */
  @media (max-width: 479.98px) { .tabs { gap: 0; } .tabs a :global(svg) { display: none; } }

  /* The Access tab: its parts one under the other, each reachable by its own address. */
  .parts { display: flex; flex-wrap: wrap; gap: 4px 16px; min-height: var(--ctl-s); align-items: center; font-size: var(--t-small); }
  .parts a { display: inline-flex; align-items: center; min-height: var(--ctl-s); color: var(--muted); font-weight: 600; text-decoration: none; }
  @media (hover: hover) { .parts a:hover { color: var(--text); } }
  .parts a:active { opacity: .6; }
  :global(html[data-input='touch']) .parts a { min-height: 44px; }
  .part { display: grid; gap: 8px; min-width: 0; scroll-margin-top: calc(var(--adm-top, var(--top-h)) + 100px); }
  @media (max-width: 899.98px), (max-height: 599.98px) { .part { scroll-margin-top: calc(var(--adm-top, var(--top-h)) + 56px); } }
  .part:empty { display: none; }

  .rl { grid-template-columns: minmax(0, 1fr) auto; }
  .rl .v { justify-content: flex-end; }
  .dn { color: var(--red); }
  .rl small :global(svg) { display: inline-block; vertical-align: -2px; margin-right: 3px; }
  .rn { font-size: var(--t-small); color: var(--text); }
  .give { flex-wrap: nowrap; }
  .give select { flex: 1; min-width: 0; max-width: 260px; background: var(--bg); }
</style>
