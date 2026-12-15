<script lang="ts">
  // The old account page: Account is a Settings tab now (/me/settings/account). The #hash stays.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import State from '$lib/components/State.svelte';
  import { ACCOUNT } from '$lib/account/settings';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';

  onMount(() => void goto(`${ACCOUNT}${page.url.hash}`, { replaceState: true }));
</script>

<ColumnLayout top><State kind="loading" title="Opening your account settings…" /></ColumnLayout>
