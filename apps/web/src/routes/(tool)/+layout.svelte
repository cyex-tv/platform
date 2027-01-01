<script lang="ts">
  // The signed-in pages (your emotes, sets, channels, account, admin). The root layout already
  // draws the one AppHeader and Footer; this layout only signs you in (or sends you to /signin)
  // and frames the page: under /admin the admin layout's frame (AdminShell); Settings in the
  // profile's own frame (its head and tab row, SettingsFrame); the few other /me pages frame themselves.
  import { onMount } from 'svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { ApiError } from '$lib/api';
  import { isSettingsPath } from '$lib/account/settings';
  import SettingsFrame from '$lib/account/SettingsFrame.svelte';
  import PageTitle from '$lib/components/PageTitle.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import { problemTitle } from '$lib/components/problem';
  import ToolSkeleton from '$lib/tool/ToolSkeleton.svelte';
  import { openSignedOut } from '$lib/tool/open-pages';
  import { isAdmin, loadMe, session } from '$lib/tool/session.svelte';

  let { children } = $props();
  useToolButtons(); // the tool pages' buttons are .ui-btn; shared components follow
  let problem = $state(false);
  // Signed out on a page that opens without an account (openSignedOut): the page is drawn, with session.me null.
  let guest = $state(false);

  const path = $derived(page.url.pathname);
  // Under /admin with staff permissions: the admin layout (admin/+layout.svelte) draws the frame.
  const adminPath = $derived(path === '/admin' || path.startsWith('/admin/'));
  const admin = $derived(adminPath && isAdmin(session.me));

  // Settings (and the Editors page it lists) have their own rail; the other /me pages frame themselves.
  const settings = $derived(isSettingsPath(path));
  // No rail: a /me page outside Settings (staff under /admin get the admin rail; before the
  // account is known, the path says which).
  const framed = $derived(!settings && (session.me ? !admin : !adminPath));

  // A retry keeps the problem on screen until the answer is in, so the page's Try again button can tell it worked.
  async function signIn(fresh = false) {
    try {
      await loadMe({ fresh });
      problem = false;
    } catch (e) {
      if (e instanceof ApiError && e.code === 'signed_out') {
        problem = false;
        if (openSignedOut(page.url)) {
          guest = true;
          return;
        }
        await goto(`/signin?back=${encodeURIComponent(page.url.pathname + page.url.search)}`, { replaceState: true });
        return;
      }
      problem = true;
    }
  }
  onMount(() => signIn());
  // On from there to a page that needs an account: it asks to sign in, as on a first visit.
  $effect(() => {
    if (guest && !session.me && !openSignedOut(page.url)) void signIn();
  });
  const ready = $derived(!!session.me || (guest && openSignedOut(page.url)));
</script>

{#snippet body()}
  {#if problem}
    <PageTitle title={problemTitle('server')} />
    <Problem cause="server" level={1} onretry={() => signIn(true)} />
  {:else if !ready}
    <PageTitle title="Loading… - cyex.tv" />
    <ToolSkeleton />
  {:else}
    {@render children()}
  {/if}
{/snippet}

{#if adminPath && (admin || (!session.me && !problem))}
  <!-- Staff under /admin: the admin layout draws its own frame (full-height rail, no band), and its
       loading line before the account is known, so the frame is there from the first paint. -->
  {@render children()}
{:else if framed}
  <!-- A /me page draws its own frame (with the page wrapper); the sign-in states get a plain one. -->
  <div class="ui-page" class:pending={!problem && !ready}>
    {#if problem || !ready}<div class="wrap me-wait">{@render body()}</div>{:else}{@render children()}{/if}
  </div>
{:else if settings && session.me}
  <!-- Settings: the profile's frame (head, tab row, panel); the section is the page. -->
  <SettingsFrame>{@render children()}</SettingsFrame>
{:else}
  <!-- Before the account is known (or when it failed): a plain frame with the loading line or the problem. -->
  <div class="ui-page" class:pending={!problem && !session.me}>
    <div class="wrap me-wait">{@render body()}</div>
  </div>
{/if}

<style>
  /* While the account is unknown the page is a loading line: the footer waits (hidden, not
     removed) so the page growing doesn't shove a visible footer down. */
  :global(main:has(.ui-page.pending) + .footer) { visibility: hidden; }
  .me-wait { padding-top: var(--rail-gap); padding-bottom: 48px; }
</style>
