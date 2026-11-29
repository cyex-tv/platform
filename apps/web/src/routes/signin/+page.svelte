<script lang="ts">
  import { page } from '$app/state';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import SignInChoices from '$lib/shell/SignInChoices.svelte';

  const back = $derived(page.url.searchParams.get('back') ?? '/me');
</script>

<svelte:head>
  <title>Sign in - cyex.tv</title>
  <meta name="description" content="Sign in to cyex.tv with Twitch or Kick." />
</svelte:head>

<!-- Sign-in links open the pop-up over the page you're on (lib/shell/signin.svelte.ts); this page is
     for the rest: the signed-in pages' redirect, a link opened in a new tab, no script. -->
<ColumnLayout top>
  <div class="center">
    <section class="flat" aria-labelledby="signin-h">
      <h1 class="page-title" id="signin-h">Sign in</h1>
      <SignInChoices {back} />
    </section>
  </div>
</ColumnLayout>

<style>
  .center { display: grid; place-items: center; min-height: calc(70svh - var(--top-h)); padding-block: 24px; }
  .flat { display: grid; gap: 24px; width: 100%; max-width: 360px; }
  .page-title { margin: 0; text-align: center; }
</style>
