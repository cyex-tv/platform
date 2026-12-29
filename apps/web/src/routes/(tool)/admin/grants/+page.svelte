<script lang="ts">
  // Give one badge, paint or role to many accounts at once. Paste logins (one per line, or with
  // commas; `twitch:name` or `kick:name` when a login is on both), Check matches them to accounts
  // (accountsByLogin) and says which didn't match and why; Give then sends the existing grant or
  // assign call for each matched account, one after another (each audited as a single grant is),
  // and every row ends with what happened to it. Cosmetics need cosmetics.grant (the reason is optional);
  // roles need roles.assign or roles.manage, only roles you may give are offered, none is picked to
  // start with, and giving one always asks once more. The form is
  // flat rows on the left; the inspector on the right sums up who will get it and how it went.
  import { fetchWith, gql } from '$lib/api';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { topHolders } from '$lib/admin/people';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import { BATCH_MAX, loginProblem } from '$lib/admin/bulk';
  import { countLogins } from '$lib/admin/grant-logins';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { loadCatalog } from '$lib/cosmetics/store.svelte';
  import { clean, count, iso } from '$lib/format';
  import type { AccountsByLoginQuery, CosmeticKind } from '$lib/gql/graphql';
  import { refreshRoleColors } from '$lib/profile/role-refresh';
  import { ACCOUNTS_BY_LOGIN, ALL_ROLES, ASSIGN_ROLE, GRANT_COSMETIC } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Split from '$lib/admin/ui/Split.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { ApiError } from '$lib/api';

  type What = 'BADGE' | 'PAINT' | 'ROLE';
  /** Granting a badge or paint to more accounts than this asks once more, naming the count. */
  const ASK_ABOVE = 10;
  const mayCosmetics = can('cosmetics.grant');
  const mayRoles = can('roles.assign') || can('roles.manage');
  let what = $state<What>(mayCosmetics ? 'BADGE' : 'ROLE');
  let item = $state('');
  let reason = $state('');
  let text = $state('');

  const L = loader(async ({ fetch }) => {
    const [catalog, roles] = await Promise.all([
      mayCosmetics ? loadCatalog({ unreleased: true }) : null,
      mayRoles ? gql(ALL_ROLES, {}, fetch).then((r) => r.roles.filter((x) => x.assignable)) : [],
    ]);
    return { badges: catalog ? [...catalog.badges.values()] : [], paints: catalog ? [...catalog.paints.values()] : [], roles };
  });
  const choices = $derived.by(() => {
    const d = L.data;
    if (!d) return [];
    if (what === 'BADGE') return d.badges.map((b) => ({ id: b.id, name: badgeName(b) }));
    if (what === 'PAINT') return d.paints.map((p) => ({ id: p.id, name: p.name }));
    return d.roles.map((r) => ({ id: r.id, name: r.name }));
  });
  $effect(() => {
    // A new kind: its first choice, unless the pick is still one of them. The first role is the most
    // senior one, so a role has to be picked.
    if (!choices.some((c) => c.id === item)) item = what === 'ROLE' ? '' : (choices[0]?.id ?? '');
  });
  const options = $derived(
    [
      ...(mayCosmetics ? [{ value: 'BADGE' as What, label: 'Badge' }, { value: 'PAINT' as What, label: 'Paint' }] : []),
      ...(mayRoles ? [{ value: 'ROLE' as What, label: 'Role' }] : []),
    ].map((o) => ({ ...o, disabled: !!running })),
  );

  // The pasted list, read as you type; checked against accounts on Check.
  const parsed = $derived(countLogins(text));
  type Row = AccountsByLoginQuery['accountsByLogin'][number] & { result?: { ok: boolean; text: string } };
  let rows = $state<Row[] | null>(null);
  let checkedText = $state('');
  let checking = $state(false);
  let emptyCheck = $state(false);
  let running = $state<{ done: number; total: number } | null>(null);
  const stale = $derived(rows !== null && checkedText !== text);
  // Two logins of one account (nora_byte and twitch:nora_byte) are one recipient: the first line
  // counts as the account, each later one is a repeat (login -> the line it repeats). Entered
  // lines = accounts + repeats + not found.
  const repeatOf = $derived.by(() => {
    const first = new Map<string, string>();
    const out = new Map<string, string>();
    for (const r of rows ?? []) {
      if (!r.account) continue;
      const was = first.get(r.account.id);
      if (was !== undefined) out.set(r.login, was);
      else first.set(r.account.id, r.login);
    }
    return out;
  });
  const matched = $derived(rows?.filter((r) => r.account && !r.result && !repeatOf.has(r.login)) ?? []);
  const unmatched = $derived(rows?.filter((r) => !r.account).length ?? 0);
  const found = $derived((rows?.length ?? 0) - unmatched - repeatOf.size);
  const hasReason = $derived(what !== 'ROLE');
  const itemName = $derived(choices.find((c) => c.id === item)?.name ?? '');
  const people = $derived(`${count(matched.length)} ${matched.length === 1 ? 'account' : 'accounts'}`);
  const doneCount = $derived(rows?.filter((r) => r.result?.ok).length ?? 0);
  const failCount = $derived(rows?.filter((r) => r.result && !r.result.ok).length ?? 0);

  async function check(ev?: SubmitEvent) {
    ev?.preventDefault();
    if (checking) return;
    if (!parsed.valid) {
      emptyCheck = true;
      return;
    }
    emptyCheck = false;
    checking = true;
    try {
      rows = (await gql(ACCOUNTS_BY_LOGIN, { logins: parsed.logins })).accountsByLogin;
      checkedText = text;
    } catch (e) {
      fail(e);
    } finally {
      checking = false;
    }
  }

  async function give() {
    if (!rows || running || !item) return;
    // Settled when the run starts: the calls go out one by one, and the form is still there.
    const given = { role: what === 'ROLE', kind: what as CosmeticKind, id: item, name: clean(itemName), reason: reason.trim() || null };
    const todo = matched;
    running = { done: 0, total: todo.length };
    let ok = 0;
    for (const [i, r] of todo.entries()) {
      try {
        if (given.role) await gql(ASSIGN_ROLE, { accountId: r.account!.id, roleId: given.id });
        else await gql(GRANT_COSMETIC, { input: { accountId: r.account!.id, kind: given.kind, cosmeticId: given.id, reason: given.reason } });
        r.result = { ok: true, text: given.role ? 'Role assigned' : 'Granted' };
        ok++;
      } catch (e) {
        const code = e instanceof ApiError ? e.code : '';
        if (code === 'signed_out') {
          fail(e);
          break;
        }
        r.result = { ok: false, text: code === 'already_owned' ? 'Already has it' : e instanceof Error && e.message ? e.message : 'Failed' };
      }
      running = { done: i + 1, total: todo.length };
    }
    running = null;
    if (given.role) refreshRoleColors();
    const left = todo.length - ok;
    notify(`Granted ${given.name} to ${count(ok)} ${ok === 1 ? 'account' : 'accounts'}${left ? `; ${count(left)} failed` : ''}.`, left > 0 && ok === 0);
  }

  // Add someone by name: the picked person's first login joins the list (`platform:login`).
  function addPerson(person: Person | null) {
    const id = person?.identities[0];
    if (!id) return;
    const line = `${id.platform.toLowerCase()}:${id.login}`;
    if (text.split(/[\n,]/).some((l) => l.trim().toLowerCase() === line.toLowerCase())) return;
    text = text.trim() ? `${text.replace(/\s+$/, '')}\n${line}` : line;
  }

  function reset() {
    rows = null;
    text = '';
    checkedText = '';
  }
</script>

<svelte:head><title>Bulk grant - Admin - cyex.tv</title></svelte:head>

{#if !mayCosmetics && !mayRoles}
  <Bar title="Bulk grant" />
  <State title="You don’t have access.">Requires “Grant cosmetics” or “Assign roles”.</State>
{:else}
<Split label="Summary" open={true} onclose={() => {}} stack="top">
  <Bar title="Bulk grant" count={parsed.valid ? `${count(parsed.valid)} ${parsed.valid === 1 ? 'login' : 'logins'}` : null} />
  <LoadGate source={L} label="Loading items…">
  {#snippet children()}
    <form onsubmit={check} aria-label="Bulk grant">
      <section class="adm-flat" aria-labelledby="step-what">
        <h2 class="adm-label" id="step-what">What to grant</h2>
        {#if options.length > 1}
          <div class="adm-lv">
            <span class="l">Type</span>
            <div class="v"><Segmented label="Item type" size="s" options={options} value={what} onchange={(v) => (what = v)} /></div>
          </div>
        {/if}
        <label class="adm-lv">
          <span class="l">{what === 'BADGE' ? 'Badge' : what === 'PAINT' ? 'Paint' : 'Role'}</span>
          <span class="v">
            {#if choices.length}
              <select class="ui-input" bind:value={item} disabled={!!running}>
                {#if what === 'ROLE'}<option value="">Pick a role</option>{/if}
                {#each choices as c (c.id)}<option value={c.id}>{clean(c.name)}</option>{/each}
              </select>
            {:else}
              <span class="ui-hint">{what === 'ROLE' ? 'No role you may give.' : `No ${what === 'BADGE' ? 'badges' : 'paints'} yet.`}</span>
            {/if}
          </span>
        </label>
        {#if hasReason}
          <label class="adm-lv">
            <span class="l">Reason<small>Optional, kept in the audit log</small></span>
            <span class="v"><input class="ui-input" type="text" bind:value={reason} maxlength="500" placeholder="Event prize, November" disabled={!!running} /></span>
          </label>
        {/if}
      </section>

      <section class="adm-flat" aria-labelledby="step-who">
        <h2 class="adm-label" id="step-who">Recipients <span class="n" id="logins-count" aria-live="polite">
          {#if parsed.logins.length}{count(parsed.valid)} ready{#if parsed.odd.length}<span class="miss">{' · '}{count(parsed.odd.length)} can’t be a login</span>{/if}{#if parsed.extra}<span class="miss">{' · '}{count(parsed.extra)} over the {BATCH_MAX} a check takes</span>{/if}{:else}none yet{/if}
        </span></h2>
        <label class="adm-lv top">
          <span class="l">Logins<small>One per line, or separated by commas. Write <code>twitch:</code> or <code>kick:</code> first when a login is on both.</small></span>
          <span class="v">
            <textarea class="ui-input logins" rows="7" bind:value={text} spellcheck="false" autocomplete="off" disabled={!!running}
              placeholder={'nora\nkick:lumen_fox\ntwitch:cat_jammer'} aria-describedby="logins-count"></textarea>
          </span>
        </label>
        <div class="adm-lv">
          <span class="l">Add someone<small>By name or login; their login joins the list.</small></span>
          <span class="v"><UserFilter label="Add someone" hideLabel placeholder="Name or login" width="260px" value="" onchange={(_, p) => addPerson(p)}
            top={mayCosmetics ? (signal) => topHolders(signal, fetchWith) : undefined} topLabel="Hold the most" /></span>
        </div>
        {#if emptyCheck && !parsed.valid}<p class="ui-error empty" role="alert">Enter at least one login.</p>{/if}
        {#if parsed.odd.length}<p class="ui-hint odd"><bdi>{parsed.odd.slice(0, 3).join(', ')}{parsed.odd.length > 3 ? ', …' : ''}</bdi></p>{/if}
        <div class="adm-lv">
          <span class="l"></span>
          <div class="v">
            <button class="ui-btn secondary small" type="submit" disabled={checking || !!running}>
              {#if checking}<span class="ui-spinner small" aria-hidden="true"></span>{/if}Check logins
            </button>
            {#if rows}<button class="ui-btn ghost small" type="button" onclick={reset} disabled={!!running}>Start over</button>{/if}
          </div>
        </div>
      </section>
    </form>

    <section class="adm-flat" aria-labelledby="res-title" aria-busy={checking}>
      <h2 id="res-title" class="adm-label">Account check
        {#if rows}<span class="n">{count(found)} found{#if repeatOf.size}{' · '}{count(repeatOf.size)} repeated{/if}{#if unmatched}{' · '}<span class="miss">{count(unmatched)} not found</span>{/if}</span>{/if}
      </h2>
      {#if !rows}
        <p class="ui-hint none">Not checked yet. Check logins to preview matched accounts and any errors.</p>
      {:else}
        {#if stale}<p class="ui-hint stale"><Icon name="refresh" size={14} /> The list changed since your last check. Check logins again before granting.</p>{/if}
        <ul class="adm-rows res">
          {#each rows as r (r.login)}
            <li class:bad={!r.account}>
              <span class="login adm-num"><bdi>{r.login}</bdi></span>
              <span class="who">
                {#if r.account}<AccountLink id={r.account.id} name={r.account.displayName} />{#if repeatOf.has(r.login)}<span class="rep"> · same as <bdi>{repeatOf.get(r.login)}</bdi></span>{/if}{:else}<span class="ui-error">{loginProblem(r.problem)}</span>{/if}
              </span>
              <span class="rs">
                {#if r.result}<span class="adm-flags"><span class:ok={r.result.ok} class:warn={!r.result.ok}>{r.result.text}</span></span>{/if}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/snippet}
  </LoadGate>

  {#snippet panel()}
    <div class="adm-ip-head"><span class="adm-label">Summary</span></div>
    <div class="adm-ip-body">
      <section class="adm-sec">
        <h2 class="adm-name"><bdi>{itemName ? clean(itemName) : 'Nothing picked'}</bdi></h2>
        <p class="adm-flags"><span>{what === 'BADGE' ? 'Badge' : what === 'PAINT' ? 'Paint' : 'Role'}</span></p>
      </section>
      <section class="adm-sec">
        <h3 class="adm-label">Recipients</h3>
        <dl class="adm-kv">
          <dt>Logins entered</dt><dd>{count(parsed.valid)}</dd>
          <dt>Accounts found</dt><dd>{rows ? count(found) : 'Not checked'}</dd>
          {#if rows && repeatOf.size}<dt>Repeated logins</dt><dd>{count(repeatOf.size)}</dd>{/if}
          {#if rows}<dt>Not found</dt><dd>{count(unmatched)}</dd>{/if}
          <dt>Ready to grant</dt><dd>{rows ? count(matched.length) : 'n/a'}</dd>
          {#if rows && doneCount + failCount > 0}<dt>Granted</dt><dd>{count(doneCount)}</dd><dt>Failed</dt><dd>{count(failCount)}</dd>{/if}
        </dl>
      </section>
      <section class="adm-sec">
        {#if running}
          <p class="ui-hint adm-num" aria-live="polite">Granting {count(running.done)} of {count(running.total)}…</p>
        {:else if rows}
          <p class="ui-hint">{#if matched.length}{clean(itemName) || 'Nothing selected'} will be granted to {count(matched.length)} {matched.length === 1 ? 'account' : 'accounts'}.{:else}No eligible accounts.{/if}</p>
        {/if}
        <div class="adm-acts">
          {#if matched.length > ASK_ABOVE || what === 'ROLE'}
            <Confirm tone="plain" wide label="Grant to {count(matched.length)}" confirm={what === 'ROLE' ? `Click again: ${iso(itemName)} for ${people}` : `Click again to grant to ${people}`} onconfirm={give}>
              {#snippet trigger(props)}
                <button class="ui-btn primary" type="button" {...props}
                  disabled={!rows || !!running || stale || !matched.length || !item}>
                  Grant to {count(matched.length)}
                </button>
              {/snippet}
            </Confirm>
          {:else}
            <button class="ui-btn primary" type="button" onclick={give}
              disabled={!rows || !!running || stale || !matched.length || !item}>
              Grant to {count(matched.length)}
            </button>
          {/if}
        </div>
      </section>
    </div>
  {/snippet}
</Split>
{/if}

<style>
  form { display: grid; }
  .logins { resize: vertical; min-height: 140px; width: 100%; font-family: var(--font-mono, ui-monospace, monospace); font-size: 13px; }
  :global(html[data-input='touch']) .logins { font-size: 16px; }
  code { font-size: 12px; }
  .adm-lv .v .ui-input { flex: 1 1 200px; min-width: 0; }
  .adm-lv.top { align-items: start; }
  .odd { margin: 0; overflow-wrap: anywhere; }
  .none { margin: 0; }
  .empty { margin: 0; }
  .rep { color: var(--muted); }
  .miss { color: var(--red); }
  .stale { display: flex; align-items: center; gap: 6px; margin: 0; color: var(--yellow); }
  .res li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto; gap: 12px; align-items: center; min-height: 40px; padding: 0; }
  .login { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who .ui-error { margin: 0; font-size: var(--t-small); }
  .ui-spinner.small { width: 13px; height: 13px; }
  @media (max-width: 639.98px) {
    .res li { grid-template-columns: minmax(0, 1fr) auto; padding-block: 6px; }
    .who { grid-column: 1 / -1; grid-row: 2; }
  }
</style>
