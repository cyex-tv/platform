<script lang="ts">
  // The code page of device sign-in (ADR 0083, RFC 8628). An app with no browser of its own (a
  // bot, a console tool) showed a code such as BCDF-GHJK; you type it here. Signed out, you sign in
  // with Twitch or Kick and come back to this address (a `?code=` stays). Signed in, the code
  // field takes the code (any case, with or without the dash), and Continue looks it up: the
  // card names the app and who made it, what it may do and which account it gets, and warns to go on
  // only if you started this. An app held to its scopes (`onlyScopes`) is said to do nothing else, in
  // place of what every app can read. Allow or Deny
  // answers the app, which finishes on its own; nothing here sends you anywhere. A `?code=` in
  // the link is looked up once, without asking you to press Continue; the card then shows that code
  // large and asks whether it is the one on your device, ticked before Allow. Allow works once the
  // card was in front for a second (read-first), and only for the account it names: signed in as
  // someone else in another tab, the page loads again (same-account). Once answered, Close this
  // window closes the tab where the browser lets a page do that, and says so where it doesn't.
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { ApiError, signInUrl, signOut } from '$lib/api';
  import { EVERY_APP_READS } from '$lib/app-auth';
  import Avatar from '$lib/components/Avatar.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import State from '$lib/components/State.svelte';
  import { approveCode, type DeviceRequest, formatCode, homepageHost, isCompleteCode, lookupCode, madeBy } from '$lib/device-auth';
  import { clean } from '$lib/format';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import { readFirst } from '$lib/tool/read-first.svelte';
  import { stillMe, watchAccount } from '$lib/tool/same-account';
  import { forgetMe, loadMe, type Me } from '$lib/tool/session.svelte';

  let status = $state<'loading' | 'signin' | 'enter' | 'ready' | 'done' | 'failed'>('loading');
  let me = $state<Me | null>(null);
  let entry = $state(formatCode(page.url.searchParams.get('code') ?? ''));
  /** The code in the field was typed here, so it was read off the device. One that came with the link may be someone else's. */
  let typed = $state(false);
  /** The person ticked that a link's code is the one on their device. */
  let matches = $state(false);
  let request = $state<DeviceRequest | null>(null);
  let busy = $state<'look' | 'allow' | 'deny' | 'switch' | null>(null);
  let problem = $state('');
  let allowed = $state(false);
  let appName = $state('');
  /** The browser kept the tab open: it lets a page close only a tab that a page or link opened. */
  let stuck = $state(false);

  const here = $derived(`${page.url.pathname}${page.url.search}`);
  const who = $derived(me?.identities.find((i) => i.platform === me?.displayPlatform) ?? me?.identities[0] ?? null);
  const name = $derived(clean(who?.displayName ?? '') || clean(who?.login ?? '') || 'Your account');
  const host = $derived(homepageHost(request?.client.homepage));
  const ready = $derived(isCompleteCode(entry));
  const read = readFirst(() => status === 'ready');
  const mayAllow = $derived(read.done && (typed || matches));
  $effect(() => watchAccount(() => (status === 'enter' || status === 'ready' ? me?.id : null), undefined, true));

  async function load() {
    status = 'loading';
    problem = '';
    try {
      me = await loadMe({ fresh: true }).catch((e) => {
        if (e instanceof ApiError && e.code === 'signed_out') return null;
        throw e;
      });
    } catch {
      status = 'failed';
      return;
    }
    if (!me) {
      status = 'signin';
      return;
    }
    status = 'enter';
    if (ready) await look();
  }

  onMount(load);

  /** Signed out in the middle of a call: back to signing in, the code kept in the link. */
  function signedOut() {
    me = null;
    request = null;
    status = 'signin';
  }

  async function look() {
    if (busy || !ready) return;
    busy = 'look';
    problem = '';
    matches = false;
    try {
      request = await lookupCode(entry);
      status = 'ready';
    } catch (err) {
      if (err instanceof ApiError && err.code === 'signed_out') signedOut();
      else problem = err instanceof ApiError ? err.message : 'Couldn’t check that code. Try again.';
    } finally {
      busy = null;
    }
  }

  async function decide(allow: boolean) {
    if (busy || !request || (allow && !mayAllow)) return;
    busy = allow ? 'allow' : 'deny';
    problem = '';
    try {
      // Another account signed in meanwhile: the page is loading again, so the buttons stay off.
      if (allow && !(await stillMe())) return;
      appName = await approveCode(request.userCode, request.scopes.map((s) => s.id), allow);
      allowed = allow;
      status = 'done';
      busy = null;
    } catch (err) {
      busy = null;
      if (err instanceof ApiError && err.code === 'signed_out') signedOut();
      else if (err instanceof ApiError && err.code === 'device_code_invalid') {
        // Expired or used while the card was open: back to the field with the reason.
        request = null;
        status = 'enter';
        problem = err.message;
      } else problem = err instanceof ApiError ? err.message : 'Couldn’t complete sign-in. Try again.';
    }
  }

  function shut() {
    stuck = false;
    window.close();
    // Still running a moment later means the browser refused.
    setTimeout(() => (stuck = true), 200);
  }

  function again() {
    stuck = false;
    request = null;
    entry = '';
    problem = '';
    status = 'enter';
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
    busy = null;
    signedOut();
  }
</script>

<svelte:head>
  <title>{request ? `Allow ${request.client.name}` : 'Enter a code'} - cyex.tv</title>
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
    {:else}
      <section class="card" aria-labelledby="activate-h">
        {#if status === 'done'}
          <div class="app">
            <span class="tile" aria-hidden="true"><Mark size={26} /></span>
            <h1 class="page-title" id="activate-h">{allowed ? 'All set' : 'Access denied'}</h1>
          </div>
          <p class="lead done" role="status">
            {allowed ? `You can go back to ${appName}.` : `Access denied. ${appName} wasn’t granted access.`}
          </p>
          <div class="choices two">
            <button class="btn btn-s big" type="button" onclick={again}>Enter another code</button>
            <button class="btn btn-s btn-primary big" type="button" onclick={shut}>Close this window</button>
          </div>
          {#if stuck}<p class="fine note" role="status">Your browser kept this tab open. You can close it yourself.</p>{/if}
        {:else if status === 'ready' && request && me}
          <div class="app">
            <span class="tile" aria-hidden="true">{#if request.client.builtIn}<Mark size={26} />{:else}<Icon name="grid" size={24} />{/if}</span>
            <div class="app-text">
              <h1 class="page-title" id="activate-h">Allow <bdi>{request.client.name}</bdi>?</h1>
              <p class="sub">by <bdi>{madeBy(request.client)}</bdi></p>
            </div>
          </div>
          <p class="warn">
            {request.client.builtIn ? 'Only continue if you started this sign-in.' : 'Not made by cyex.tv. Only continue if you started this sign-in and trust the app.'}
          </p>
          {#if request.client.description}<p class="lead desc"><bdi>{request.client.description}</bdi></p>{/if}
          {#if host}
            <p class="fine site"><a href={request.client.homepage} rel="noopener noreferrer nofollow" target="_blank">{host}</a></p>
          {/if}
          {#if typed}<p class="fine site">Code <span class="mono">{request.userCode}</span></p>{/if}

          <p class="lead"><bdi>{request.client.name}</bdi> wants to:</p>
          <ul class="scopes">
            {#each request.scopes as scope (scope.id)}
              <li><span class="tick" aria-hidden="true"><Icon name="check" /></span>{scope.description}</li>
            {/each}
          </ul>
          <p class="fine reads">{request.client.onlyScopes ? 'It can’t read or change anything else on your account.' : EVERY_APP_READS}</p>

          {#if !typed}
            <div class="match">
              <p class="match-code mono" data-testid="link-code">{request.userCode}</p>
              <p id="match-q"><strong>Does this match the code on your device?</strong> If someone sent you this link, choose Deny.</p>
              <label class="ui-check"><input type="checkbox" bind:checked={matches} disabled={busy !== null} aria-describedby="match-q" />It’s the code on my device</label>
            </div>
          {/if}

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
            <button class="btn btn-s btn-primary big" type="button" onclick={() => decide(true)} disabled={busy !== null || !mayAllow}>
              {busy === 'allow' ? 'Allowing…' : 'Allow'}
            </button>
          </div>
          <p class="fine note">
            This app can’t upload emotes or change or delete your account. To remove it later, go to
            <a href="/me/settings/account#connected-apps">Settings → Account → Connected apps</a>.
          </p>
        {:else}
          <div class="app">
            <span class="tile" aria-hidden="true"><Mark size={26} /></span>
            <div class="app-text">
              <h1 class="page-title" id="activate-h">{status === 'signin' ? 'Sign in to enter a code' : 'Enter your code'}</h1>
              <p class="sub">The app showed you a code, such as BCDF-GHJK.</p>
            </div>
          </div>

          {#if status === 'signin'}
            <p class="lead">Sign in with your cyex.tv account. You’ll return here automatically.</p>
            <div class="choices">
              <a class="btn btn-s big" href={signInUrl('twitch', here)}>Continue with Twitch</a>
              <a class="btn btn-s big" href={signInUrl('kick', here)}>Continue with Kick</a>
            </div>
          {:else if me}
            <form
              class="code"
              onsubmit={(e) => {
                e.preventDefault();
                void look();
              }}
            >
              <label class="lbl" for="user-code">Code</label>
              <input
                id="user-code"
                class="ui-input mono big-input"
                type="text"
                inputmode="text"
                autocomplete="off"
                autocapitalize="characters"
                spellcheck="false"
                maxlength="12"
                placeholder="BCDF-GHJK"
                value={entry}
                oninput={(e) => {
                  entry = formatCode(e.currentTarget.value);
                  e.currentTarget.value = entry;
                  typed = true;
                  problem = '';
                }}
              />
              {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
              <button class="btn btn-s btn-primary big" type="submit" disabled={!ready || busy !== null}>
                {busy === 'look' ? 'Checking…' : 'Continue'}
              </button>
            </form>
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
          {/if}
        {/if}
      </section>
    {/if}
  </div>
</ColumnLayout>

<style>
  /* The same centred card as /authorize. */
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
  /* A code that came with the link: as large as on a device's screen, with the question it is for. */
  .match { display: grid; justify-items: start; gap: 8px; margin-top: 20px; padding: 14px 16px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--bg); }
  .match p { margin: 0; font-size: var(--t-ui); line-height: 1.5; color: var(--text); }
  .match .ui-check { font-size: var(--t-ui); font-weight: 600; }
  .match .match-code { font-size: 28px; font-weight: 600; line-height: 1.2; letter-spacing: 0.08em; }
  .tick { flex: none; display: inline-grid; place-items: center; width: 20px; height: 20px; color: var(--accent-text); }
  .tick :global(svg) { width: 16px; height: 16px; }
  .code { display: grid; gap: 8px; margin-top: 24px; }
  .lbl { font-size: var(--t-small); font-weight: 600; }
  .big-input { height: 48px; font-size: 20px; letter-spacing: 0.12em; text-transform: uppercase; text-align: center; }
  .big-input::placeholder { text-transform: none; letter-spacing: 0.12em; }
  .account { display: flex; align-items: center; gap: 12px; margin-top: 24px; padding: 12px; border: 1px solid var(--border);
    border-radius: var(--radius-card); background: var(--bg); min-width: 0; }
  .account-text { display: grid; min-width: 0; flex: 1; }
  .account-text strong { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .account-text .fine { margin: 0; }
  .link { flex: none; border: 0; background: none; padding: 4px 2px; color: var(--accent-text); font: inherit; font-size: var(--t-ui); cursor: pointer;
    border-radius: var(--radius); }
  @media (hover: hover) { .link:hover { text-decoration: underline; text-underline-offset: 3px; } }
  .link:disabled { color: var(--muted); cursor: default; text-decoration: none; }
  .ui-error { margin: 4px 0 0; }
  .choices { display: grid; gap: 10px; margin-top: 20px; }
  .choices.two { grid-template-columns: 1fr 1fr; }
  .big { width: 100%; height: 44px; justify-content: center; font-size: var(--t-ui); }
  .btn.big:not(.btn-primary) { background: var(--bg); }
  .note { margin: 16px 0 0; }
  .note a { color: var(--text-sub, var(--muted)); text-decoration: underline; text-underline-offset: 3px; }
  @media (max-width: 639.98px) { .big-input { font-size: 20px; } }
  @media (max-width: 479.98px) { .choices.two { grid-template-columns: 1fr; } .choices.two .btn-primary { order: -1; } }
</style>
