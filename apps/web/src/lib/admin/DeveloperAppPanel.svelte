<script lang="ts">
  // One developer app in the inspector (ADR 0100): its state, what it is used for in numbers (who is
  // signed in is never said), its scopes with the figures each one makes possible, how it signs
  // people in, and with apps.revoke revoking and restoring it. With apps.scopes the scopes are
  // checkboxes with Save and Reset, always laid out, so nothing moves when one is ticked.
  import { gql } from '$lib/api';
  import { useCopied } from '$lib/clipboard.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import { serverMessage } from '$lib/components/problem';
  import Segmented from '$lib/components/Segmented.svelte';
  import { clean, count, dateTime } from '$lib/format';
  import { APP_SCOPES, scopeLabel } from '$lib/account/developers';
  import { DEVELOPER_APP_STATS, RESTORE_DEVELOPER_APP, SET_DEVELOPER_APP_SCOPES } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { safeHomepage, sameScopes, statusHint, statusLabel, type StaffApp } from './developer-apps';
  import RevokeAppDialog from './RevokeAppDialog.svelte';
  import StatChart from './StatChart.svelte';
  import { dayText, sum } from './stats';

  let { app, onchange }: { app: StaffApp; onchange: (app: StaffApp) => void } = $props();

  const mayScope = $derived(can('apps.scopes'));
  const mayRevoke = $derived(can('apps.revoke'));
  const copied = useCopied();
  let revoking: RevokeAppDialog;

  const RANGES = [
    { value: '7', label: '7 days' },
    { value: '30', label: '30 days' },
    { value: '90', label: '90 days' },
  ];
  let range = $state('30');
  const id = $derived(app.id);
  const S = loader(async ({ fetch }) => (await gql(DEVELOPER_APP_STATS, { id, days: Number(range) }, fetch)).developerAppStats ?? null);
  type Stats = NonNullable<typeof S.data>;
  // Another range keeps the old figures on screen until the new ones are in.
  let last = $state.raw<{ id: string; data: Stats } | null>(null);
  $effect(() => {
    if (S.data) last = { id, data: S.data };
  });
  const stats = $derived(S.data ?? (last?.id === id ? last.data : null));
  const n = (v: number | undefined) => (v === undefined ? '' : count(v));
  /** The counts start after the range does, so the range is shorter than it says. */
  const late = $derived(!!stats && stats.days.length < Number(range));

  let draft = $state<string[]>([]);
  let busy = $state(false);
  let problem = $state('');
  let actProblem = $state('');
  // Another app, or this one changed: start from what it has.
  const base = $derived(`${app.id} ${app.scopes.join(' ')}`);
  $effect(() => {
    void base;
    draft = [...app.scopes];
    problem = '';
    actProblem = '';
  });
  const dirty = $derived(!sameScopes(draft, app.scopes));
  const note = $derived(problem || (draft.length ? '' : 'An app needs at least one scope. To stop it, revoke it.'));
  const tick = (scope: string, on: boolean) => {
    problem = '';
    draft = on ? [...draft, scope] : draft.filter((s) => s !== scope);
  };
  const said = (e: unknown) => (e instanceof Error && e.message ? e.message : serverMessage());

  async function saveScopes() {
    if (busy || !dirty || !draft.length) return;
    busy = true;
    problem = '';
    try {
      const r = (await gql(SET_DEVELOPER_APP_SCOPES, { id: app.id, scopes: draft })).setDeveloperAppScopes as StaffApp;
      notify(`Saved the scopes of ${r.name}.`);
      onchange(r);
      void S.reload();
    } catch (e) {
      problem = said(e);
    } finally {
      busy = false;
    }
  }
  async function restore() {
    if (busy) return;
    busy = true;
    actProblem = '';
    try {
      const r = (await gql(RESTORE_DEVELOPER_APP, { id: app.id })).restoreDeveloperApp as StaffApp;
      notify(`Restored ${r.name}.`);
      onchange(r);
    } catch (e) {
      actProblem = said(e);
    } finally {
      busy = false;
    }
  }
  function revoked(r: StaffApp) {
    actProblem = '';
    onchange(r);
    void S.reload();
  }

  const home = $derived(safeHomepage(app.homepage));
  const gone = 'Deleted account';
</script>

{#snippet figures(scope: string)}
  {@const s = stats?.scopes.find((x) => x.scope === scope)}
  <span class="fig adm-num">{#if s}{count(s.users)} {s.users === 1 ? 'person' : 'people'}, {count(s.uses)} {s.uses === 1 ? 'call' : 'calls'}{:else if app.blockedScopes.includes(scope)}Removed by staff{/if}</span>
{/snippet}

<div class="adm-ip-body">
  <section class="adm-sec">
    <h2 class="adm-name"><bdi>{clean(app.name)}</bdi></h2>
    <p class="adm-flags">
      <span class:ok={app.status === 'ACTIVE'} class:warn={app.status === 'REVOKED'}>{statusLabel(app.status)}</span>
      {#if statusHint(app.status)}<span class="hint">{statusHint(app.status)}</span>{/if}
    </p>
    {#if app.description}<p class="said"><bdi>{clean(app.description)}</bdi></p>{/if}
    {#if app.revokedAt}
      <dl class="adm-kv">
        <dt>Revoked</dt><dd class="mono">{dateTime(app.revokedAt)}</dd>
        <dt>By</dt><dd>{#if app.revokedBy}<bdi>{clean(app.revokedBy.displayName)}</bdi>{:else}{gone}{/if}</dd>
        <dt>Reason</dt><dd class="why">{#if app.revokedReason}<bdi>{clean(app.revokedReason)}</bdi>{:else}None given{/if}</dd>
      </dl>
    {/if}
  </section>

  <section class="adm-sec" aria-busy={S.loading}>
    <h3 class="adm-label">Signed in now</h3>
    <dl class="adm-facts four">
      <div><dt>People</dt><dd class="mono">{n(stats?.users)}</dd></div>
      <div><dt>Sessions</dt><dd class="mono">{n(stats?.sessions)}</dd></div>
      <div><dt>Used in 7 days</dt><dd class="mono">{n(stats?.activeWeek)}</dd></div>
      <div><dt>Used in 30 days</dt><dd class="mono">{n(stats?.activeMonth)}</dd></div>
    </dl>
  </section>

  <section class="adm-sec" aria-busy={S.loading}>
    <div class="head">
      <h3 class="adm-label">Usage</h3>
      <Segmented label="Period" size="s" options={RANGES} value={range} onchange={(v) => (range = v)} />
    </div>
    <dl class="adm-facts three">
      <div><dt>Requests</dt><dd class="mono">{stats ? count(sum(stats.days, 'requests')) : ''}</dd></div>
      <div><dt>Sign-ins</dt><dd class="mono">{stats ? count(sum(stats.days, 'signIns')) : ''}</dd></div>
      <div><dt>Refused calls</dt><dd class="mono">{stats ? count(sum(stats.days, 'refused')) : ''}</dd></div>
    </dl>
    <p class="hint line">{#if stats}{late ? `Counted since ${dayText(stats.countedFrom)}. ` : ''}Refused calls needed a scope the app doesn’t have.{/if}</p>
    <div class="charts">
      {#if stats}
        <div class="chart"><h4>Requests per day</h4><StatChart label="Requests per day" rows={stats.days} size="day" kind="columns" height={140} series={[{ key: 'requests', label: 'Requests', how: 'sum', color: 1 }]} /></div>
        <div class="chart"><h4>Sign-ins per day</h4><StatChart label="Sign-ins per day" rows={stats.days} size="day" kind="columns" height={140} series={[{ key: 'signIns', label: 'Sign-ins', how: 'sum', color: 3 }]} /></div>
      {:else if S.error}
        <p class="ui-error" role="alert">{S.error}</p>
        <div><button class="ui-btn secondary small" type="button" onclick={() => S.reload()}>Try again</button></div>
      {:else}
        <span class="sr-only" role="status">Loading usage…</span>
      {/if}
    </div>
  </section>

  <section class="adm-sec">
    <h3 class="adm-label">Scopes</h3>
    {#if mayScope}
      <fieldset class="scopes" disabled={busy}>
        <legend class="sr-only">What the app may do</legend>
        {#each APP_SCOPES as s (s.id)}
          <label class="scope">
            <input type="checkbox" checked={draft.includes(s.id)} onchange={(e) => tick(s.id, e.currentTarget.checked)} />
            <span class="what">{s.label}</span>
            {@render figures(s.id)}
          </label>
        {/each}
      </fieldset>
      <p class="hint">Removing a scope stops it at once for everyone signed in, and the owner can’t add it back. Adding one counts only for new sign-ins.</p>
      <p class="ui-error err" role="alert">{note}</p>
      <div class="adm-acts row">
        <button class="ui-btn primary small" type="button" disabled={!dirty || !draft.length || busy} onclick={saveScopes}>Save scopes</button>
        <button class="ui-btn secondary small" type="button" disabled={!dirty || busy} onclick={() => { draft = [...app.scopes]; problem = ''; }}>Reset</button>
      </div>
    {:else}
      <ul class="scopes">
        {#each [...app.scopes, ...app.blockedScopes] as s (s)}
          <li class="scope"><span class="what">{scopeLabel(s)}</span>{@render figures(s)}</li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="adm-sec">
    <h3 class="adm-label">Details</h3>
    <dl class="adm-kv">
      <dt>Owner</dt>
      <dd>
        {#if app.owner}<a class="own" href="/admin/users/{encodeURIComponent(app.owner.id)}"><Avatar src={app.owner.avatar} name={app.owner.displayName} size={16} tone="tool" /><bdi>{clean(app.owner.displayName)}</bdi></a>{:else}{gone}{/if}
      </dd>
      <dt>Client ID</dt>
      <dd class="mono id">
        <span>{app.clientId}</span>
        <button class="ui-btn secondary small" type="button" onclick={() => copied.copy(app.clientId)} aria-label="Copy client ID">{copied.copied ? 'Copied' : copied.failed ? 'Failed' : 'Copy'}</button>
      </dd>
      {#if app.homepage}
        <dt>Homepage</dt>
        <dd class="mono">{#if home}<a href={home} target="_blank" rel="noopener noreferrer nofollow">{app.homepage}</a>{:else}{app.homepage}{/if}</dd>
      {/if}
      <dt>Device sign-in</dt><dd>{app.deviceSignIn ? 'On' : 'Off'}</dd>
      {#if app.redirectPath}<dt>Redirect path</dt><dd class="mono">{app.redirectPath}</dd>{/if}
      {#each app.redirectUris as uri, i (uri)}<dt>{i ? '' : app.redirectUris.length > 1 ? 'Redirect URIs' : 'Redirect URI'}</dt><dd class="mono">{uri}</dd>{/each}
      <dt>Registered</dt><dd class="mono">{dateTime(app.createdAt)}</dd>
      <dt>Changed</dt><dd class="mono">{dateTime(app.updatedAt)}</dd>
      <dt>Last used</dt><dd class="mono">{app.lastUsedAt ? dateTime(app.lastUsedAt) : 'Never'}</dd>
    </dl>
  </section>

  {#if mayRevoke}
    <section class="adm-sec">
      <h3 class="adm-label">Manage</h3>
      <p class="hint">{app.revokedAt ? 'Restoring lets people sign in with it again. Sessions that ended stay ended.' : 'Revoking signs everyone out of the app and stops new sign-ins until staff restore it.'}</p>
      <div class="adm-acts row">
        {#if app.revokedAt}
          <Confirm label="Restore app" confirm="Click again to restore" tone="plain" {busy} onconfirm={restore}>
            {#snippet trigger(props)}<button {...props} class="ui-btn secondary" type="button" disabled={busy}>Restore app</button>{/snippet}
          </Confirm>
        {:else}
          <button class="ui-btn danger" type="button" disabled={busy} onclick={() => revoking.open(app)}>Revoke app</button>
        {/if}
      </div>
      <p class="ui-error err" role="alert">{actProblem}</p>
    </section>
  {/if}
</div>
<RevokeAppDialog bind:this={revoking} onrevoked={revoked} />

<style>
  .hint { margin: 0; font-size: var(--t-fine); line-height: 1.45; color: var(--dim); }
  /* Two lines on a narrow panel, one on a wide one; there before the figures are. */
  .line { min-height: 2.9em; }
  .said { margin: 0; font-size: var(--t-small); line-height: 1.5; overflow-wrap: anywhere; }
  .why { white-space: pre-wrap; font-weight: 400; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; flex-wrap: wrap; }
  .adm-facts.four { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  .adm-facts.three { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  /* The figure's line is kept while it loads. */
  .adm-facts dd { min-height: 1.5em; }
  /* The room of the two charts, kept while they load. */
  .charts { container-type: inline-size; display: grid; gap: 12px; align-content: start; min-height: 412px; }
  .chart { min-width: 0; }
  .chart h4 { margin: 0; font-size: var(--t-small); font-weight: 600; }
  .chart :global(.legend.blank) { display: none; }
  .scopes { display: grid; min-width: 0; margin: 0; padding: 0; border: 0; list-style: none; }
  .scope { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 2px 10px; min-height: 40px; padding: 6px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); line-height: 1.35; }
  li.scope { grid-template-columns: minmax(0, 1fr) auto; }
  .scope:last-child { border-bottom: 0; }
  .scope input { margin: 0; }
  label.scope { cursor: pointer; }
  .fig { color: var(--dim); font-size: var(--t-fine); text-align: right; }
  .err { margin: 0; min-height: 1.4em; line-height: 1.4; }
  .own { display: inline-flex; align-items: center; justify-content: flex-end; gap: 6px; max-width: 100%; }
  .own bdi { min-width: 0; overflow-wrap: anywhere; }
  .id { display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
  .id .ui-btn { flex: none; width: 68px; padding-inline: 0; }
  .adm-kv a { overflow-wrap: anywhere; }
  @media (max-width: 479.98px) {
    .adm-facts.four { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .scope, li.scope { grid-template-columns: auto minmax(0, 1fr); }
    li.scope { grid-template-columns: minmax(0, 1fr); }
    .fig { grid-column: -2 / -1; text-align: left; min-height: 1.4em; }
    label.scope { min-height: 44px; }
  }
</style>
