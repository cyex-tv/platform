// The header's main links and the channel list the empty header search shows. Pure, so the
// rules (who sees which link, how channels are ordered) are tested.
import type { IconName } from '$lib/components/Icon.svelte';
import { ADMIN, EMOTES, type ShellLink } from './account';

const under = (base: string) => (p: string) => p === base || p.startsWith(`${base}/`);

export const STORE: ShellLink = { href: '/shop', label: 'Shop', icon: 'shopping-bag', match: under('/shop') };
export const SUBSCRIPTION: ShellLink = {
  href: '/me/subscription',
  label: 'Subscription',
  icon: 'star',
  match: under('/me/subscription'),
};
export const HELP: ShellLink = { href: '/help', label: 'Help', icon: 'help', match: under('/help') };

/** The fields of the signed-in account the nav reads. */
export type NavViewer = { permissions: readonly string[]; subscribed?: boolean } | null | undefined;

/** Whether a subscription period (paid or gifted) is running now: the API's `me.subscribed`. */
export function hasSubscription(me: NavViewer): boolean {
  return me?.subscribed === true;
}

/**
 * The header's links: Emotes and Shop for everyone (the shop is browsable signed out; buying asks to
 * sign in), Subscription for subscribers, Help for everyone and Admin for staff.
 */
export function headerLinks(me: NavViewer, admin: boolean): ShellLink[] {
  const out = [EMOTES, STORE];
  if (hasSubscription(me)) out.push(SUBSCRIPTION);
  out.push(HELP);
  if (me && admin) out.push(ADMIN);
  return out;
}

export type ChannelRole = 'OWNER' | 'ACCOUNT_EDITOR' | 'SET_EDITOR';

/** Highest first: your own channels, then accounts you edit, then accounts whose sets you edit. */
export const ROLE_ORDER: readonly ChannelRole[] = ['OWNER', 'ACCOUNT_EDITOR', 'SET_EDITOR'];

type Ranked = { role: ChannelRole; channel: { login: string; platform: string } };

type Editable = Ranked & {
  channel: { account: { id: string; displayName: string; avatar?: string | null } };
  onlySets?: readonly { id: string; name: string }[] | null;
};
export type EditableAccount = {
  id: string;
  name: string;
  avatar: string | null;
  /** The sets you are limited to; null when you aren't. */
  only: readonly { id: string; name: string }[] | null;
};

/** The channels you edit as people: each account once, however many platforms it has connected. */
export function editableAccounts(list: readonly Editable[]): EditableAccount[] {
  const seen = new Map<string, EditableAccount>();
  for (const { channel, onlySets } of sortChannels(list)) {
    const a = channel.account;
    if (!seen.has(a.id)) seen.set(a.id, { id: a.id, name: a.displayName || channel.login, avatar: a.avatar ?? null, only: onlySets ?? null });
  }
  return [...seen.values()];
}

/** What a limited row says: the set's name, or how many; nothing when you can edit every set. */
export function onlyLabel(only: EditableAccount['only']): string | null {
  if (!only?.length) return null;
  return only.length === 1 ? only[0].name : `${only.length} sets`;
}

/** By role (owner, account editor, set editor), then login A to Z ignoring case, then platform. Unknown roles go last. */
export function sortChannels<T extends Ranked>(list: readonly T[]): T[] {
  const rank = (r: string) => {
    const i = ROLE_ORDER.indexOf(r as ChannelRole);
    return i < 0 ? ROLE_ORDER.length : i;
  };
  return [...list].sort(
    (a, b) =>
      rank(a.role) - rank(b.role) ||
      a.channel.login.localeCompare(b.channel.login, 'en', { sensitivity: 'base' }) ||
      a.channel.platform.localeCompare(b.channel.platform),
  );
}
