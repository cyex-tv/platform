<script lang="ts">
  // Admin: every app people can sign in to with cyex.tv (ADR 0100), newest first: who registered it,
  // its state, scopes, how many people are signed in and when it was last used. Any of apps.view,
  // apps.scopes and apps.revoke opens it; the inspector offers only what each one allows. The search,
  // the filters, the page and the picked app (?q= ?status= ?scope= ?sort= ?page= ?app=) live in the
  // address. The old list stays while the next one loads, so searching doesn't blank the page.
  import { goto } from '$app/navigation';
  import { page as route } from '$app/state';
  import { onDestroy, tick } from 'svelte';
  import { gql } from '$lib/api';
  import { APP_SCOPES } from '$lib/account/developers';
  import { appFilters, appQuery, appsHref, scopeShort, SORTS, STATES, statusLabel, type StaffApp } from '$lib/admin/developer-apps';
  import DeveloperAppPanel from '$lib/admin/DeveloperAppPanel.svelte';
  import { APP_PERMISSIONS } from '$lib/admin/permissions';
  import { age } from '$lib/admin/reports';
  import { pageRange } from '$lib/admin/shop-orders';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { gridKeys } from '$lib/admin/ui/pick';
  import Split from '$lib/admin/ui/Split.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, date, dateTime } from '$lib/format';
  import { DEVELOPER_APP, DEVELOPER_APPS } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader, type Loader } from '$lib/tool/loader.svelte';
  import { can } from '$lib/tool/session.svelte';

  const PER = 30;
  // The loaders below start with the page, before the gate decides: without a permission they ask for nothing.
  const view = $derived(APP_PERMISSIONS.some(can));
  const f = $derived(appFilters(route.url.searchParams));
  const q = $derived(f.q);
  const status = $derived(f.state);
  const scope = $derived(f.scope);
  const sort = $derived(f.sort);
  const pageNo = $derived(f.page);
  const pickedId = $derived(route.url.searchParams.get('app'));
  const go = (patch: Parameters<typeof appsHref>[1]) => goto(appsHref(route.url, patch), { replaceState: true, keepFocus: true, noScroll: true });

  type Page = { items: StaffApp[]; total: number };
  const L = loader(async ({ fetch }): Promise<Page> =>
    !view ? { items: [], total: 0 } : ((await gql(DEVELOPER_APPS, { page: pageNo, perPage: PER, ...appQuery({ q, state: status, scope, sort, page: pageNo }) }, fetch)).developerApps as Page),
  );
  let kept = $state.raw<Page | null>(null);
  $effect(() => {
    if (L.data) kept = L.data;
  });
  const list: Loader<Page> = {
    get data() { return L.data ?? (L.error ? null : kept); },
    get error() { return L.error; },
    get cause() { return L.cause; },
    get loading() { return L.loading; },
    reload: () => L.reload(),
    set: (v) => L.set(v),
  };
  // The picked app on its own: a link to one on another page still opens it, and it stays after a change moves it out of the list.
  const direct = loader(async ({ fetch }) => (pickedId && view ? (((await gql(DEVELOPER_APP, { id: pickedId }, fetch)).developerApp ?? null) as StaffApp | null) : null));
  const picked = $derived<StaffApp | null>((direct.data?.id === pickedId ? direct.data : null) ?? list.data?.items.find((a) => a.id === pickedId) ?? null);
  const missing = $derived(!!pickedId && !picked && !direct.loading && !direct.error);
  const filtered = $derived(!!q.trim() || !!status || !!scope);

  function changed(a: StaffApp) {
    direct.set(a);
    if (L.data) L.set({ ...L.data, items: L.data.items.map((x) => (x.id === a.id ? a : x)) });
    void L.reload();
  }

  // The search goes into the address a moment after the typing stops.
  // svelte-ignore state_referenced_locally
  let typed = $state(q);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));
  function search() {
    clearTimeout(timer);
    timer = setTimeout(() => void go({ q: typed.trim() }), 250);
  }
  function clear() {
    clearTimeout(timer);
    typed = '';
    void go({ q: '', status: '', scope: '' });
  }

  let body = $state<HTMLElement>();
  const pick = (id: string | null) => void go({ app: id });
  // Closing the inspector puts focus back on the app's row.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => body?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }
  const now = Date.now();
</script>

<svelte:head><title>{picked ? `${clean(picked.name)} - Developer apps` : 'Developer apps'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Gate permission="apps.view" any={['apps.scopes', 'apps.revoke']}>
  <Split label="Developer app" size="l" open={!!picked || missing || !!(pickedId && direct.error)} onclose={() => pick(null)}>
    <Bar title="Developer apps" count={list.data ? `${count(list.data.total)} ${list.data.total === 1 ? 'app' : 'apps'}` : null}>
      {#snippet tools()}
        <label class="adm-find grow">
          <Icon name="search" size={15} />
          <span class="sr-only">Search apps</span>
          <input class="ui-input" type="search" bind:value={typed} oninput={search} placeholder="App, client ID or owner…" autocomplete="off" spellcheck="false" maxlength="100" />
        </label>
        <label class="tb">
          <span class="sr-only">Status</span>
          <select class="ui-input" value={status} onchange={(e) => go({ status: e.currentTarget.value })}>
            {#each STATES as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
          </select>
        </label>
        <label class="tb">
          <span class="sr-only">Scope</span>
          <select class="ui-input" value={scope} onchange={(e) => go({ scope: e.currentTarget.value })}>
            <option value="">Any scope</option>
            {#each APP_SCOPES as s (s.id)}<option value={s.id}>{scopeShort(s.id)}</option>{/each}
          </select>
        </label>
        <label class="tb">
          <span class="sr-only">Sort</span>
          <select class="ui-input" value={sort} onchange={(e) => go({ sort: e.currentTarget.value })}>
            {#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
          </select>
        </label>
      {/snippet}
    </Bar>

    <LoadGate source={list} label="Loading apps…">
      {#snippet children(r)}
        {#if !r.items.length}
          <State title={filtered ? 'No apps match.' : pageNo > 1 ? 'No apps on this page.' : 'No developer apps yet.'}>
            {filtered ? 'Try another search or filter.' : pageNo > 1 ? '' : 'Apps people register under Settings, Account show up here.'}
            {#snippet actions()}{#if filtered}<button class="ui-btn secondary" type="button" onclick={clear}>Clear filters</button>{/if}{#if pageNo > 1}<button class="ui-btn secondary" type="button" onclick={() => go({ page: 1 })}>First page</button>{/if}{/snippet}
          </State>
        {:else}
          {@const rg = pageRange(pageNo, PER, r.total, r.items.length)}
          <div class="fit" aria-busy={L.loading}>
            <div class="cols" aria-hidden="true"><span>App</span><span>Status</span><span>Scopes</span><span class="r">People</span><span class="r">Last used</span><span class="r">Created</span></div>
            <ul class="adm-rows sheet" bind:this={body} use:gridKeys aria-label="Developer apps">
              {#each r.items as a, i (a.id)}
                <li class="row">
                  <button class="item" type="button" data-item={a.id} aria-current={a.id === pickedId ? 'true' : undefined} tabindex={(r.items.some((x) => x.id === pickedId) ? a.id === pickedId : i === 0) ? 0 : -1} onclick={() => pick(a.id)}>
                    <span class="hd">
                      <span class="nm"><bdi>{clean(a.name)}</bdi></span>
                      <span class="st adm-flags"><span class:warn={a.status === 'REVOKED'}>{statusLabel(a.status)}</span></span>
                    </span>
                    <span class="by">by {#if a.owner}<bdi>{clean(a.owner.displayName)}</bdi>{:else}a deleted account{/if}</span>
                    <span class="sc"><span class="sr-only">Scopes: </span>{a.scopes.map(scopeShort).join(', ')}{#if a.blockedScopes.length}<span class="cut">, {count(a.blockedScopes.length)} removed</span>{/if}</span>
                    <span class="us adm-num">{count(a.users)}<span class="u">&nbsp;{a.users === 1 ? 'person' : 'people'}</span></span>
                    <span class="lu adm-num" title={a.lastUsedAt ? dateTime(a.lastUsedAt) : undefined}><span class="u">{#if a.lastUsedAt}Used&nbsp;{/if}</span>{a.lastUsedAt ? age(a.lastUsedAt, now) : 'Never used'}</span>
                    <span class="cr adm-num" title={dateTime(a.createdAt)}><span class="u">Created&nbsp;</span>{date(a.createdAt)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </div>
          {#if rg.pages > 1}
            <nav class="adm-pager" aria-label="Pages">
              <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1} onclick={() => go({ page: pageNo - 1 })}><Icon name="chevron-left" size={14} />Previous</button>
              <span>{count(rg.from)}-{count(rg.to)} of {count(r.total)}</span>
              <button class="ui-btn secondary small" type="button" disabled={pageNo >= rg.pages} onclick={() => go({ page: pageNo + 1 })}>Next<Icon name="chevron-right" size={14} /></button>
            </nav>
          {/if}
        {/if}
      {/snippet}
    </LoadGate>

    {#snippet empty()}
      <div class="adm-ip-head"><span class="adm-label">Developer app</span></div>
      <p class="none">{pickedId ? 'Loading…' : 'Select an app to see how it’s used and what it may do.'}</p>
    {/snippet}

    {#snippet panel()}
      <div class="adm-ip-head">
        <span class="adm-label">Developer app</span>
        <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
      </div>
      {#if picked}
        <DeveloperAppPanel app={picked} onchange={changed} />
      {:else if direct.error}
        <div class="adm-ip-body"><div class="adm-sec"><p class="ui-error" role="alert">{direct.error}</p><div><button class="ui-btn secondary small" type="button" onclick={() => direct.reload()}>Try again</button></div></div></div>
      {:else}
        <p class="none">There is no app with this ID. Its owner may have deleted it.</p>
      {/if}
    {/snippet}
  </Split>
</Gate>

<style>
  .fit { container-type: inline-size; }
  .sheet { border-top: 0; }
  .tb { display: block; min-width: 0; }
  .tb select { width: auto; min-width: 128px; max-width: 100%; }
  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }

  /* Beside the inspector: three lines a row, the facts at the right. */
  .cols { display: none; }
  .item { display: grid; grid-template-columns: minmax(0, 1fr) auto; grid-template-areas: 'hd lu' 'by us' 'sc cr'; align-items: baseline; gap: 3px 12px; width: 100%;
    padding: 10px 12px; border: 0; background: none; color: var(--muted); font: inherit; font-size: var(--t-fine); text-align: left; cursor: pointer; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  /* Picked: a fill and a bold name, no bar and no ring. */
  .item[aria-current='true'] { background: var(--surface-hover); }
  .item[aria-current='true'] .nm { font-weight: 700; }
  @media (hover: hover) { .item:hover:not([aria-current='true']) { background: var(--row-hover); } }
  .nm, .by, .sc { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hd { grid-area: hd; display: flex; align-items: baseline; gap: 10px; min-width: 0; }
  .nm { color: var(--text); font-size: var(--t-small); font-weight: 600; }
  .by { grid-area: by; }
  .st { flex: none; }
  .sc { grid-area: sc; }
  .us { grid-area: us; }
  .lu { grid-area: lu; }
  .cr { grid-area: cr; }
  .us, .lu, .cr { text-align: right; white-space: nowrap; }
  .cut { color: var(--text); }

  /* Room for columns: one head, one or two lines a row. */
  @container (min-width: 760px) {
    .cols, .item { display: grid; grid-template-columns: minmax(0, 1.2fr) 72px minmax(0, 1fr) 64px 92px 92px; column-gap: 16px; padding-inline: 12px; }
    .cols { height: 32px; align-items: center; border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); white-space: nowrap; }
    .cols .r { text-align: right; }
    .item { grid-template-areas: 'nm st sc us lu cr' 'by st sc us lu cr'; align-items: center; row-gap: 0; height: 56px; padding-block: 8px; }
    .hd { display: contents; }
    .nm { grid-area: nm; align-self: end; }
    .st { grid-area: st; }
    .by { align-self: start; }
    .sc { white-space: normal; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; line-height: 1.4; }
    .u { display: none; }
  }
  @media (max-width: 899.98px) { .tb { flex: 1 1 128px; } .tb select { width: 100%; min-width: 0; } }
</style>
