<script lang="ts">
  import { page } from '$app/state';
  import { signInRestriction } from '$lib/profile/restriction';
  import RestrictionNotice from '$lib/profile/RestrictionNotice.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';
  import SignInChoices from '$lib/shell/SignInChoices.svelte';

  const back = $derived(page.url.searchParams.get('back') ?? '/me');
  // Where the API sends a browser whose whole account is restricted.
  const restriction = $derived(signInRestriction(page.url.searchParams));
</script>

<svelte:head>
  <title>Sign in - cyex.tv</title>
  <meta name="description" content="Sign in to cyex.tv with Twitch, Kick or Discord." />
</svelte:head>

<!-- Sign-in links open the pop-up over the page you're on (lib/shell/signin.svelte.ts); this page is
     for the rest: the signed-in pages' redirect, a link opened in a new tab, no script. -->
<ColumnLayout top>
  <div class="center">
    <section class="flat" aria-labelledby="signin-h">
      {#if restriction}<RestrictionNotice {restriction} />{/if}
      <SignInChoices {back} page titleId="signin-h" />
    </section>
  </div>
</ColumnLayout>

<style>
  .center { display: grid; place-items: center; min-height: calc(70svh - var(--top-h)); padding-block: 24px; }
  .flat { width: 100%; max-width: 400px; }
</style>
