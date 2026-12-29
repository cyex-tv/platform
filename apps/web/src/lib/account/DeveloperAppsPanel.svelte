<script lang="ts">
  // Developers → Apps (ADR 0083): apps you register so people can sign in to them with cyex.tv,
  // by the browser flow (a loopback redirect path of your choosing) and/or a device code at
  // /activate, and/or a registered https redirect URI for sign-in from a website. Each row shows the name, the public client ID with Copy, what the app may do and
  // how people sign in; Register and Edit open the same form in a dialog, Delete signs everyone out of the app.
  // An app staff revoked (ADR 0100) says so with their reason and has no buttons; a scope they removed can't be ticked.
  // Apps are public clients: there is no secret to keep or show. Up to 5 per account.
  import { onMount } from 'svelte';
  import PanelState from '$lib/admin/ui/PanelState.svelte';
  import { ApiError, gql } from '$lib/api';
  import { useCopied } from '$lib/clipboard.svelte';
  import { serverMessage } from '$lib/components/problem';
  import Dialog from '$lib/components/Dialog.svelte';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import { count, date } from '$lib/format';
  import type { MyAppsQuery } from '$lib/gql/graphql';
  import { CREATE_APP, DELETE_APP, MY_APPS, UPDATE_APP } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { Gate } from '$lib/tool/gate.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import { type AppInput, appHint, appPayload, appProblem, APP_SCOPES, MAX_APPS, MAX_REDIRECT_URIS, scopeLabel } from './developers';

  type App = MyAppsQuery['myApps'][number];
  const gate = new Gate(800);
  const copied = useCopied();
  /** Everyone may (the User role); a role can take it away. */
  const mayRegister = $derived(can('apps.register'));
  let copiedId = $state('');
  let apps = $state<App[] | null>(null);
  let unread = $state('');
  let dialog: Dialog;
  /** The app in the dialog, `'new'` for registering one. */
  let editing = $state('new');
  let was = $state('');
  let problem = $state('');
  let deleting = $state<string | null>(null);

  const blank = (): AppInput => ({ name: '', description: '', homepage: '', scopes: APP_SCOPES.map((s) => s.id), deviceSignIn: false, redirectPath: '', redirectUris: [] });
  let form = $state<AppInput>(blank());

  async function load() {
    unread = '';
    try {
      apps = (await gql(MY_APPS, {})).myApps;
    } catch (err) {
      unread = err instanceof Error ? err.message : serverMessage();
    }
  }
  onMount(load);

  const changed = $derived(JSON.stringify(form) !== was);
  const full = $derived((apps?.length ?? 0) >= MAX_APPS);
  const revoked = $derived(!!apps?.some((a) => a.revokedAt));
  /** Scopes staff took off any of your apps: the one being edited may keep what it has. */
  const blocked = $derived(new Set((apps ?? []).flatMap((a) => a.blockedScopes)));
  const has = $derived(apps?.find((a) => a.id === editing)?.scopes ?? []);
  const locked = (scope: string) => blocked.has(scope) && !has.includes(scope);

  function open(app: App | null) {
    problem = '';
    editing = app ? app.id : 'new';
    form = app
      ? { name: app.name, description: app.description ?? '', homepage: app.homepage ?? '', scopes: [...app.scopes], deviceSignIn: app.deviceSignIn, redirectPath: app.redirectPath ?? '', redirectUris: [...app.redirectUris] }
      : { ...blank(), scopes: APP_SCOPES.map((s) => s.id).filter((s) => !blocked.has(s)) };
    was = JSON.stringify(form);
    dialog.open();
  }

  function pick(id: string, on: boolean) {
    form.scopes = on ? [...new Set([...form.scopes, id])] : form.scopes.filter((s) => s !== id);
  }

  function addUri() {
    if (form.redirectUris.length < MAX_REDIRECT_URIS) form.redirectUris = [...form.redirectUris, ''];
  }

  const save = (e: SubmitEvent) => {
    e.preventDefault();
    // Before the gate: a form that sends nothing can be pressed again at once.
    problem = appProblem(form) ?? '';
    if (problem) return;
    return gate.run(async () => {
      try {
        if (editing === 'new') {
          const r = await gql(CREATE_APP, { input: appPayload(form) });
          apps = [...(apps ?? []), r.createApp];
          notify(`Registered ${r.createApp.name}.`);
        } else {
          const r = await gql(UPDATE_APP, { id: editing, input: appPayload(form) });
          apps = (apps ?? []).map((a) => (a.id === r.updateApp.id ? r.updateApp : a));
          notify(`Saved ${r.updateApp.name}.`);
        }
        dialog.close();
      } catch (err) {
        problem = err instanceof ApiError ? err.message : serverMessage();
      }
    });
  };

  async function remove(a: App) {
    deleting = a.id;
    try {
      await gql(DELETE_APP, { id: a.id });
      apps = (apps ?? []).filter((x) => x.id !== a.id);
      notify(`Deleted ${a.name}. Everyone signed in with it was signed out.`);
    } catch (err) {
      fail(err);
    } finally {
      deleting = null;
    }
  }

  async function copyId(a: App) {
    copiedId = a.id;
    await copied.copy(a.clientId);
  }
</script>

<Section title="Apps" id="apps-h" count={apps ? `${count(apps.length)}/${MAX_APPS}` : undefined} lead="Register an app so people can sign in to it with their cyex.tv account. Apps are public clients: there’s no secret, just a client ID. People see your name and “Not made by cyex.tv” when they approve it.">
  {#if unread}
    <PanelState problem={unread} what="your apps" onretry={load} />
  {:else if apps === null}
    <div class="skel" aria-hidden="true"></div>
  {:else}
    {#each apps as a (a.id)}
      <Row label={a.name} truncate hint={appHint(a)}>
        <div class="app">
          <code class="ui-mono cid" title="Client ID">{a.clientId}</code>
          <button class="ui-btn secondary small" type="button" onclick={() => copyId(a)} aria-label="Copy client ID of {a.name}">
            {copiedId === a.id && copied.copied ? 'Copied' : copiedId === a.id && copied.failed ? 'Copy failed' : 'Copy'}
          </button>
          {#if !a.revokedAt}
            <button class="ui-btn secondary small" type="button" onclick={() => open(a)} aria-label="Edit {a.name}">Edit</button>
            {#if !a.blockedScopes.length}<Confirm label="Delete" name={a.name} confirm="Click again to delete and sign everyone out" busy={deleting === a.id} onconfirm={() => remove(a)} wide />{/if}
          {/if}
        </div>
      </Row>
      {#if a.revokedAt}
        <p class="staff"><b>Revoked by staff</b> on {date(a.revokedAt)}. Nobody can sign in with it, and it can’t be changed or deleted.{#if a.revokedReason}{' '}Reason: <bdi>{a.revokedReason}</bdi>{/if}</p>
      {:else if a.blockedScopes.length}
        <p class="staff"><b>Removed by staff:</b> {a.blockedScopes.map(scopeLabel).join(', ')}. You can’t add {a.blockedScopes.length === 1 ? 'it' : 'them'} back or delete the app.</p>
      {/if}
      {#if a.redirectUris.length}<p class="uris ui-mono">{a.redirectUris.join('  ')}</p>{/if}
    {:else}
      <p class="empty">No apps yet. Register one to get a client ID.</p>
    {/each}
    <div class="new">
      <button class="ui-btn secondary" type="button" onclick={() => open(null)} disabled={full || revoked || !mayRegister}>Register an app</button>
    </div>
    {#if !mayRegister}<p class="hint">Your account can’t register new apps. Apps you already have keep working.</p>{:else if revoked}<p class="hint">You can’t register new apps while one of yours is revoked.</p>{:else if full}<p class="hint">You’ve reached the limit of {MAX_APPS} apps. Delete one to register another.</p>{/if}
    <p class="hint">Deleting an app signs out everyone signed in with it. <a href="/developers#app-sign-in">How app sign-in works</a></p>
  {/if}
</Section>

<Dialog bind:this={dialog} title={editing === 'new' ? 'Register an app' : 'Edit app'} class="app-dialog" wide busy={gate.busy} guard={changed} onsubmit={save}>
  <div class="form">
    <label class="lbl" for="app-name">Name</label>
    <input id="app-name" class="ui-input" type="text" maxlength="40" placeholder="Shown when people sign in" bind:value={form.name} />
    <label class="lbl" for="app-desc">Description <span class="opt">optional</span></label>
    <input id="app-desc" class="ui-input" type="text" maxlength="200" placeholder="What the app does" bind:value={form.description} />
    <label class="lbl" for="app-home">Homepage <span class="opt">optional</span></label>
    <input id="app-home" class="ui-input" type="url" inputmode="url" placeholder="https://example.com" bind:value={form.homepage} />
    <fieldset class="pick">
      <legend class="lbl">What it may do</legend>
      {#each APP_SCOPES as s (s.id)}
        <label class="chk"><input type="checkbox" checked={form.scopes.includes(s.id)} disabled={locked(s.id)} onchange={(ev) => pick(s.id, ev.currentTarget.checked)} /> {s.label}{locked(s.id) ? ' (removed by staff)' : ''}</label>
      {/each}
    </fieldset>
    <label class="chk"><input type="checkbox" bind:checked={form.deviceSignIn} /> Device sign-in: people enter a code at cyex.tv/activate</label>
    <label class="lbl" for="app-path">Redirect path <span class="opt">optional</span></label>
    <input id="app-path" class="ui-input ui-mono" type="text" maxlength="100" placeholder="/callback" autocomplete="off" spellcheck="false" bind:value={form.redirectPath} />
    <p class="hint">For browser sign-in: your app listens on 127.0.0.1 at this path. Leave it empty if the app only uses device sign-in.</p>
    <fieldset class="pick">
      <legend class="lbl">Redirect URIs <span class="opt">optional</span></legend>
      {#each form.redirectUris as _, i (i)}
        <div class="uri">
          <input class="ui-input ui-mono" type="url" inputmode="url" maxlength="300" aria-label="Redirect URI {i + 1}" placeholder="https://example.com/cyex/callback" autocomplete="off" spellcheck="false" bind:value={form.redirectUris[i]} />
          <button class="ui-btn ghost small" type="button" onclick={() => (form.redirectUris = form.redirectUris.filter((_, j) => j !== i))} aria-label="Remove redirect URI {i + 1}">Remove</button>
        </div>
      {/each}
      <div><button class="ui-btn secondary small" type="button" onclick={addUri} disabled={form.redirectUris.length >= MAX_REDIRECT_URIS}>Add redirect URI</button></div>
    </fieldset>
    <p class="hint">For sign-in from a website: the exact https address people come back to, up to {MAX_REDIRECT_URIS}. No localhost or IP addresses.</p>
  </div>
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={gate.busy}>{editing === 'new' ? 'Register app' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  .app { display: flex; align-items: center; gap: 8px; min-width: 0; flex-wrap: wrap; justify-content: flex-end; }
  .cid { font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .form { display: grid; gap: 8px; min-width: 0; }
  .lbl { font-size: var(--t-small); font-weight: 600; padding: 0; }
  .opt { font-weight: 400; color: var(--muted); }
  .pick { display: grid; gap: 0; margin: 0; padding: 0; border: 0; min-width: 0; }
  .chk { display: inline-flex; align-items: center; gap: 6px; min-height: 32px; padding: 4px 0; font-size: var(--t-small); line-height: 1.35; }
  .chk input { flex: none; }
  .uri { display: flex; gap: 8px; align-items: center; min-width: 0; margin-bottom: 6px; }
  .uri input { flex: 1 1 auto; min-width: 0; }
  .uris { margin: 0; padding: 0 0 8px; font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; border-bottom: 1px solid var(--border); white-space: pre-wrap; }
  .staff { margin: 0; padding: 8px 0; font-size: var(--t-small); color: var(--muted); overflow-wrap: anywhere; border-bottom: 1px solid var(--border); }
  .staff b { color: var(--text); font-weight: 600; }
  .new { padding: 10px 0; }
  .empty { margin: 0; padding: 10px 0; font-size: var(--t-small); color: var(--muted); border-bottom: 1px solid var(--border); }
  .hint { margin: 4px 0 0; font-size: var(--t-small); color: var(--muted); }
  .hint a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .skel { height: 96px; background: var(--surface-2); border-radius: 3px; }
  @media (max-width: 639.98px) { .form input.ui-input { font-size: 16px; } .app { justify-content: flex-start; } .chk { min-height: 44px; } }
</style>
