<script lang="ts">
  // Settings → Editors (also /settings/editors): who can manage your account and the accounts you
  // edit (owner rule 2026/12/22: back in Settings; editors who manage someone else's editors do it
  // on /users/<id>/editors).
  import EditorsSection from '$lib/profile/sections/EditorsSection.svelte';
</script>

<svelte:head><title>Editors - cyex.tv</title></svelte:head>

<EditorsSection />
