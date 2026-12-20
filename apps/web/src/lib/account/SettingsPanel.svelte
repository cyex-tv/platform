<script lang="ts">
  // Settings' right panel (wide screens): your account ID and the places the section you are on
  // leads to. Under 1100px it lies flat after the section (WorkspaceLayout).
  import { page } from '$app/state';
  import FactRows from '$lib/components/FactRows.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { notificationsHref, sectionHref } from '$lib/profile/rows';

  type Link = { href: string; label: string; hint?: string };
  const LINKS: Record<string, Link[]> = {
    dashboard: [
      { href: '/me/channels', label: 'Channel settings', hint: 'Schedules, personal emotes and modifiers' },
      { href: '/me/sets', label: 'Emote sets' },
    ],
    hidden: [{ href: '/search', label: 'Browse emotes', hint: 'Hide from any emote’s menu' }],
    billing: [{ href: '/shop', label: 'Shop', hint: 'Paints and badges' }],
  };
  const me = $derived(session.me);
  const links = $derived.by(() => {
    const key = page.url.pathname.match(/^\/me\/settings\/([a-z]+)/)?.[1] ?? '';
    if (key === 'notifications') return [{ href: notificationsHref(me?.id), label: 'Your notifications', hint: 'Your notification history' }];
    return LINKS[key] ?? [];
  });
</script>

{#if me}
  <PanelBlock title="Your account">
    <FactRows label="Your account" items={[{ label: 'Account ID', value: me.id, mono: true }]} />
  </PanelBlock>
  <PanelBlock title="Related">
    <LinkRows label="Related" items={[
      { href: sectionHref(me.id, 'editors'), label: 'Editors', hint: 'People who can manage your account', icon: 'users' },
      ...links,
    ]} />
  </PanelBlock>
{/if}
