<script lang="ts">
  // The frame of the Settings pages: your profile's own (the Inspector layout): your head (avatar,
  // name in your paint, roles) with a link back to the profile, the profile's tab row (LinkTabs)
  // with Overview, Appearance, Notifications, Hidden and Billing, the tab's page under it, and on
  // the right (under 1100px, after the page) what the tab does and your account's facts.
  import type { Snippet } from 'svelte';
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
  import LinkTabs from '$lib/components/LinkTabs.svelte';
  import { clean } from '$lib/format';
  import { profileOf, type PublicProfile } from '$lib/profile/data.svelte';
  import ProfileHeader from '$lib/profile/ProfileHeader.svelte';
  import { NOBODY, sectionHref } from '$lib/profile/rows';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import { session } from '$lib/tool/session.svelte';
  import SettingsPanel from './SettingsPanel.svelte';
  import { settingsTabs } from './settings';

  let { children }: { children: Snippet } = $props();

  const me = $derived(session.me!);
  const who = $derived(me.identities[0]);
  const name = $derived(clean(who?.displayName ?? ''));
  const account = $derived({ id: me.id, displayName: who?.displayName ?? '', avatar: me.avatar ?? who?.avatar });
  const relation = { mine: true, perms: NOBODY.perms };
  const items = $derived(settingsTabs(page.url.pathname));

  // The public profile (roles' colour, the ring) as the profile page shows it; the head works without it.
  let profile = $state<{ id: string; value: PublicProfile | null } | null>(null);
  $effect(() => {
    const id = me.id;
    profileOf(id)
      .then((p) => (profile = { id, value: p }))
      .catch(() => {});
  });
</script>

{#snippet actions()}
  <a class="btn btn-s" href={sectionHref(me.id, 'overview')}><Icon name="circle-user" size={15} />Your profile</a>
{/snippet}

<InspectorLayout title="About" label="About this section" narrow="after" fold headPad={false} testid="settings-panel">
  {#snippet head()}
    <ProfileHeader {account} {relation} profile={profile?.id === me.id ? profile.value : null} {actions} heading={false} facts={false} flat />
  {/snippet}
  {#snippet tabs()}
    <LinkTabs label="{name}’s settings" {items} />
  {/snippet}
  {@render children()}
  {#snippet panel()}<SettingsPanel />{/snippet}
</InspectorLayout>
