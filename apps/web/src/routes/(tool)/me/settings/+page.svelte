<script lang="ts">
  // /me/settings has no page of its own: it opens the first tab, Appearance.
  import { goto } from '$app/navigation';
  import { onMount } from 'svelte';
  import { settingsTabs } from '$lib/account/settings';

  onMount(() => void goto(settingsTabs('')[0].href, { replaceState: true }));
</script>
