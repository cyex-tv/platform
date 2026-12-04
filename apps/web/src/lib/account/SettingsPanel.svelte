<script lang="ts">
  // Settings' right panel (redesign round 2, wide screens): what the section you are on does, and
  // your account in facts (name, id, since when, connections, how you sign in), with the places
  // the section leads to. Under 1100px it lies flat after the section (WorkspaceLayout).
  import { page } from '$app/state';
  import FactRows from '$lib/components/FactRows.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import { clean, count, date } from '$lib/format';
  import { platformName } from '$lib/shell/account';
  import { session } from '$lib/tool/session.svelte';
  import { notificationsHref, sectionHref } from '$lib/profile/rows';

  type About = { title: string; text: string; links?: { href: string; label: string; hint?: string }[] };
  const ABOUT: Record<string, About> = {
    overview: {
      title: 'Overview',
      text: 'Your settings at a glance. Each card opens its tab.',
    },
    appearance: {
      title: 'Appearance',
      text: 'Theme and motion settings for this device. Saved per browser.',
    },
    notifications: {
      title: 'Notifications',
      text: 'Choose which events notify you. Important account and security notices are always delivered.',
      links: [{ href: '/me/notifications', label: 'Your notifications', hint: 'Your notification history' }],
    },
    hidden: {
      title: 'Hidden',
      text: 'Emotes and creators you’ve hidden from browse, search, and suggestions. Only you can see this list.',
      links: [{ href: '/search', label: 'Browse emotes', hint: 'Hide from any emote’s menu' }],
    },
    billing: {
      title: 'Billing',
      text: 'Your shop orders, receipts, and gifts. Payments are processed by our payment provider; cyex.tv never sees your card details.',
      links: [{ href: '/shop', label: 'Shop', hint: 'Paints and badges' }],
    },
  };
  const key = $derived.by(() => {
    const m = page.url.pathname.match(/^\/me\/settings\/([a-z]+)/);
    return m && ABOUT[m[1]] ? m[1] : 'overview';
  });
  const about = $derived(key === 'notifications' ? { ...ABOUT[key], links: [{ href: notificationsHref(session.me?.id), label: 'Your notifications', hint: 'Your notification history' }] } : ABOUT[key]);
  const me = $derived(session.me);
  const who = $derived(me?.identities[0]);
  const facts = $derived(
    me
      ? [
          { label: 'Name', value: clean(who?.displayName ?? ''), avatar: { src: me?.avatar ?? who?.avatar, name: clean(who?.displayName ?? '') } },
          { label: 'Account ID', value: me.id, mono: true },
          ...(me.createdAt ? [{ label: 'Member since', value: date(me.createdAt), mono: true }] : []),
          { label: 'Connections', value: count(me.identities.length) },
          { label: 'Platforms', value: me.identities.map((i) => platformName(i.platform)).join(', ') },
        ]
      : [],
  );
</script>

<PanelBlock title="This section">
  <p class="pb-hint">{about.text}</p>
</PanelBlock>
{#if me}
  <PanelBlock title="Your account">
    <FactRows label="Your account" items={facts} />
  </PanelBlock>
  <PanelBlock title="Related">
    <LinkRows label="Related" items={[
      { href: sectionHref(me.id, 'overview'), label: 'Your profile', hint: 'Your public profile', icon: 'circle-user' },
      { href: sectionHref(me.id, 'account'), label: 'Account', hint: 'Name, connections, and sessions', icon: 'user' },
      { href: sectionHref(me.id, 'editors'), label: 'Editors', hint: 'People who can manage your account', icon: 'users' },
      ...(about.links ?? []),
    ]} />
  </PanelBlock>
{/if}
