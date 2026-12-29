<script lang="ts">
  // The consent page of app sign-in (ADR 0021). An app such as cyex deck sent the browser here
  // through /v1/auth/app/authorize. Signed out, you sign in with Twitch or Kick and come back to
  // this same address; signed in, the card names the app, what it may do and which account it
  // gets (an app someone registered, ADR 0083, also shows who made it and that cyex.tv didn't, with a plain icon in
  // place of cyex.tv's mark). Allow works once the card was in front for a second (read-first), and only for the account
  // it names: signed in as someone else in another tab, the page loads again (same-account). Allow or Deny goes back to the app on this computer (its loopback address), which then
  // finishes on its own (an app on a website, registered with an https redirect, is sent back there instead). Nothing here is remembered: every sign-in from the app asks again.
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { ApiError, signInUrl, signOut } from '$lib/api';
  import { type AppClient, type AppRequest, answer, appClient, EVERY_APP_READS, listener, readRequest, redirectHost } from '$lib/app-auth';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import State from '$lib/components/State.svelte';
  import { homepageHost, madeBy } from '$lib/device-auth';
  import { clean } from '$lib/format';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import { readFirst } from '$lib/tool/read-first.svelte';
  import { stillMe, watchAccount } from '$lib/tool/same-account';
  import { forgetMe, loadMe, type Me } from '$lib/tool/session.svelte';

  let status = $state<'loading' | 'ready' | 'signin' | 'invalid' | 'failed' | 'done'>('loading');
  let request = $state<AppRequest | null>(null);
  let client = $state<AppClient | null>(null);
  let me = $state<Me | null>(null);
  let busy = $state<'allow' | 'deny' | 'switch' | null>(null);
  let problem = $state('');
  let allowed = $state(false);

  const here = $derived(`${page.url.pathname}${page.url.search}`);
  const who = $derived(me?.identities.find((i) => i.platform === me?.displayPlatform) ?? me?.identities[0] ?? null);
  const name = $derived(clean(who?.displayName ?? '') || clean(who?.login ?? '') || 'Your account');

  async function load() {
    status = 'loading';
    problem = '';
    request = readRequest(page.url.searchParams);
    if (!request) {
      status = 'invalid';
      return;
    }
    try {
      const [found, account] = await Promise.all([
        appClient(request.clientId),
        loadMe({ fresh: true }).catch((e) => {
          if (e instanceof ApiError && e.code === 'signed_out') return null;
          throw e;
        }),
      ]);
      if (!found) {
        status = 'invalid';
        return;
      }
      client = found;
      me = account;
      status = account ? 'ready' : 'signin';
    } catch {
      status = 'failed';
    }
  }

  onMount(load);

  const read = readFirst(() => status === 'ready');
  $effect(() => watchAccount(() => (status === 'ready' ? me?.id : null), undefined, true));

  async function decide(allow: boolean) {
    if (busy || !request || !client || (allow && !read.done)) return;
    busy = allow ? 'allow' : 'deny';
    problem = '';
    let location: string;
    try {
      // Another account signed in meanwhile: the page is loading again, so the buttons stay off.
      if (allow && !(await stillMe())) return;
      location = await answer(request, client.scopes.map((s) => s.id), allow);
    } catch (err) {
      busy = null;
      if (err instanceof ApiError && err.code === 'signed_out') {
        me = null;
        status = 'signin';
        return;
      }
      if (err instanceof ApiError && (err.code === 'unknown_client' || err.code === 'bad_redirect_uri')) {
        status = 'invalid';
        return;
      }
      problem = err instanceof ApiError && err.code === 'offline' ? err.message : 'Couldn’t complete authorization. Try again.';
      return;
    }
    allowed = allow;
    status = 'done';
    window.location.assign(location);
  }

  async function switchAccount() {
    if (busy) return;
    busy = 'switch';
    try {
      await signOut();
    } catch {
      busy = null;
      problem = 'Couldn’t sign out. Try again.';
      return;
    }
    forgetMe();
    me = null;
    busy = null;
    status = 'signin';
  }
</script>

<svelte:head>
  <title>{client ? `Allow ${client.name}` : 'Allow an app'} - cyex.tv</title>
  <meta name="robots" content="noindex" />
</svelte:head>

<ColumnLayout top>
  <div class="center">
    {#if status === 'loading'}
      <div class="wide"><State kind="loading" title="Loading…" /></div>
    {:else if status === 'failed'}
      <div class="wide">
        <State kind="error" title="Couldn’t load this page" level={1}>
          No access was granted. Try again in a moment.
          {#snippet actions()}<button class="ui-btn secondary" type="button" onclick={load}>Try again</button>{/snippet}
        </State>
      </div>
    {:else if status === 'invalid' || !request || !client}
      <div class="wide">
        <State kind="error" title="This sign-in link isn’t valid" level={1}>
          The link is incomplete or from an unrecognized app. Try signing in again from the app.
          {#snippet actions()}<a class="ui-btn secondary" href="/">Back to home</a>{/snippet}
        </State>
      </div>
    {:else}
      <section class="card" aria-labelledby="consent-h">
        <div class="app">
          <span class="tile" aria-hidden="true">{#if client.builtIn}<Mark size={26} />{:else}<Icon name="grid" size={24} />{/if}</span>
          <div class="app-text">
            <h1 class="page-title" id="consent-h">
              {status === 'signin' ? `Sign in to use ${client.name}` : `Allow ${client.name}?`}
            </h1>
            <p class="sub">by <bdi>{madeBy(client)}</bdi></p>
            {#if redirectHost(request.redirectUri)}
              <p class="sub">You’ll go back to <span class="mono">{redirectHost(request.redirectUri)}</span></p>
            {:else}
              <p class="sub">On this computer, at <span class="mono">{listener(request.redirectUri)}</span></p>
            {/if}
          </div>
        </div>

        {#if !client.builtIn}
          <p class="warn">Not made by cyex.tv. Only continue if you started this sign-in and trust the app.</p>
          {#if client.description}<p class="lead desc"><bdi>{client.description}</bdi></p>{/if}
          {#if homepageHost(client.homepage)}
            <p class="fine site"><a href={client.homepage} rel="noopener noreferrer nofollow" target="_blank">{homepageHost(client.homepage)}</a></p>
          {/if}
        {/if}
        <p class="lead"><bdi>{client.name}</bdi> wants to:</p>
        <ul class="scopes">
          {#each client.scopes as scope (scope.id)}
            <li><span class="tick" aria-hidden="true"><Icon name="check" /></span>{scope.description}</li>
          {/each}
        </ul>
        <p class="fine reads">{EVERY_APP_READS}</p>

        {#if status === 'signin'}
          <p class="lead">Sign in with your cyex.tv account. You’ll return here automatically.</p>
          <div class="choices">
            <a class="btn btn-s big" href={signInUrl('twitch', here)}>Continue with Twitch</a>
            <a class="btn btn-s big" href={signInUrl('kick', here)}>Continue with Kick</a>
          </div>
        {:else if status === 'done'}
          <p class="lead done" role="status">
            {allowed ? (redirectHost(request.redirectUri) ? `All set. Taking you back to ${redirectHost(request.redirectUri)}…` : `All set. Return to ${client.name} to finish signing in.`) : `Access denied. ${client.name} wasn’t granted access.`}
          </p>
          <p class="fine note">If nothing happens, close this tab and try again from {redirectHost(request.redirectUri) ? 'the website' : 'the app'}.</p>
        {:else if me}
          <div class="account">
            <Avatar src={who?.avatar ?? null} {name} size={32} />
            <div class="account-text">
              <span class="fine">Signed in as</span>
              <strong><bdi>{name}</bdi></strong>
            </div>
            <button class="link" type="button" onclick={switchAccount} disabled={busy !== null}>
              {busy === 'switch' ? 'Signing out…' : 'Not you?'}
            </button>
          </div>
          {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
          <div class="choices two">
            <button class="btn btn-s big" type="button" onclick={() => decide(false)} disabled={busy !== null}>
              {busy === 'deny' ? 'Denying…' : 'Deny'}
            </button>
            <button class="btn btn-s btn-primary big" type="button" onclick={() => decide(true)} disabled={busy !== null || !read.done}>
              {busy === 'allow' ? 'Allowing…' : 'Allow'}
            </button>
          </div>
          <p class="fine note">
            This app can’t upload emotes or change or delete your account. To remove it later, go to
            <a href="/me/settings/account#connected-apps">Settings → Account → Connected apps</a>.
          </p>
        {/if}
      </section>
    {/if}
  </div>
</ColumnLayout>

<style>
  /* The sign-in page's measure: one centred card. */
  .center { display: grid; justify-items: center; padding-block: clamp(24px, 6vw, 72px); }
  .wide { width: 100%; max-width: var(--measure-form); }
  .card { width: 100%; max-width: var(--measure-form); padding: clamp(20px, 4vw, 32px); border: 1px solid var(--border);
    border-radius: var(--radius-card); background: var(--surface); }
  .app { display: flex; align-items: center; gap: 14px; min-width: 0; }
  .app-text { min-width: 0; }
  .app h1 { margin: 0; text-wrap: balance; }
  .tile { flex: none; display: grid; place-items: center; width: 48px; height: 48px; border: 1px solid var(--border);
    border-radius: var(--radius-card); background: var(--bg); }
  .sub { margin: 2px 0 0; color: var(--muted); font-size: var(--t-small); }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; }
  .lead { margin: 20px 0 0; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); max-width: none; text-wrap: pretty; }
  .lead bdi { color: var(--text); font-weight: 600; }
  .lead.desc { margin-top: 12px; }
  .done { color: var(--text); }
  .warn { margin: 16px 0 0; padding: 10px 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    background: var(--bg); font-size: var(--t-small); line-height: 1.5; color: var(--text); }
  .site { margin: 8px 0 0; }
  .site a { color: var(--accent-text); text-decoration: underline; text-underline-offset: 3px; overflow-wrap: anywhere; }
  .scopes { list-style: none; margin: 10px 0 0; padding: 0; display: grid; gap: 8px; }
  .scopes li { display: flex; align-items: flex-start; gap: 10px; font-size: var(--t-ui); line-height: 1.45; color: var(--text); }
  .reads { margin: 12px 0 0; }
  .tile :global(.icon) { color: var(--muted); }
  .tick { flex: none; display: inline-grid; place-items: center; width: 20px; height: 20px; color: var(--accent-text); }
  .tick :global(svg) { width: 16px; height: 16px; }
  .account { display: flex; align-items: center; gap: 12px; margin-top: 24px; padding: 12px; border: 1px solid var(--border);
    border-radius: var(--radius-card); background: var(--bg); min-width: 0; }
  .account-text { display: grid; min-width: 0; flex: 1; }
  .account-text strong { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .account-text .fine { margin: 0; }
  .link { flex: none; border: 0; background: none; padding: 4px 2px; color: var(--accent-text); font: inherit; font-size: var(--t-ui); cursor: pointer;
    border-radius: var(--radius); }
  @media (hover: hover) { .link:hover { text-decoration: underline; text-underline-offset: 3px; } }
  .link:disabled { color: var(--muted); cursor: default; text-decoration: none; }
  .ui-error { margin: 12px 0 0; }
  .choices { display: grid; gap: 10px; margin-top: 20px; }
  .choices.two { grid-template-columns: 1fr 1fr; }
  .big { width: 100%; height: 44px; justify-content: center; font-size: var(--t-ui); }
  .btn.big:not(.btn-primary) { background: var(--bg); }
  .note { margin: 16px 0 0; }
  .note a { color: var(--text-sub, var(--muted)); text-decoration: underline; text-underline-offset: 3px; }
  @media (max-width: 479.98px) { .choices.two { grid-template-columns: 1fr; } .choices.two .btn-primary { order: -1; } }
</style>
