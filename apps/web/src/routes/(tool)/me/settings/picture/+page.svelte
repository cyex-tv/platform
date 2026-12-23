<script lang="ts">
  // Settings → Profile picture (owner rule 2026/12/04): your cyex.tv picture, its history and the
  // animated switch. In Settings and not a tab on your profile, so nothing about it is on a page
  // anyone else can open. The old profile address (?s=avatar) opens this page. Under it, once the API
  // has the feature on, your offline screen (ADR 0093).
  import OfflineScreenSection from '$lib/offline-screens/OfflineScreenSection.svelte';
  import AvatarSection from '$lib/profile/sections/AvatarSection.svelte';
</script>

<svelte:head><title>Profile picture - cyex.tv</title></svelte:head>

<div class="narrow">
  <AvatarSection />
  <OfflineScreenSection />
</div>
