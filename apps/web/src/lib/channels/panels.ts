// The channel pop-ups on the Channel dashboard (owner, 2026/12/22): Schedules and Channel settings
// are two separate buttons, each opening a dialog on the dashboard with the channels you may manage
// at its top. They replace the old /me/channels page, which now redirects here. Pure, so it is tested.
import type { EditorPermission, MyChannelsQuery } from '$lib/gql/graphql';
import { SETTINGS } from '$lib/account/settings';
import { channelAccess, managesChannels, type ChannelAccess } from '$lib/tool/editors';

export type ChannelPanel = 'settings' | 'schedules';
export type PanelChannel = MyChannelsQuery['myChannels'][number];

/** The Channel dashboard, where the pop-ups live. */
export const DASHBOARD = `${SETTINGS}/dashboard`;

/**
 * What you may do on a channel (the API's rule, channelAccess): the owner everything; an editor
 * the active set with Sets or Channel settings, the other settings with Channel settings, and
 * schedules with Set schedules (owner, 2026/12/22: each pop-up its own permission).
 * `permissions` is null for your own channel.
 */
export const accessOf = (permissions: readonly string[] | null): ChannelAccess =>
  channelAccess({ owner: permissions === null, held: new Set((permissions ?? []) as EditorPermission[]) });

/**
 * Whether an editor grant lists its channels in this pop-up: Channel settings with anything it can
 * change there (the active set or the settings); Schedules with any grant that reaches the
 * channels (managesChannels), since Sets and Channel settings may read the schedules too. Only
 * Set schedules adds or removes them (canEditSchedules).
 */
export function canManage(permissions: readonly string[], panel: ChannelPanel): boolean {
  if (panel === 'schedules') return managesChannels(permissions as EditorPermission[]);
  const a = accessOf(permissions);
  return a.pick || a.settings;
}

/** Whether you may add or remove a channel's schedules: the owner, or an editor with Set schedules. */
export const canEditSchedules = (permissions: readonly string[] | null): boolean => accessOf(permissions).schedules;

/** Whether you may switch a channel's active set by hand (the set picker, Activate now). */
export const canActivate = (permissions: readonly string[] | null): boolean => accessOf(permissions).pick;

/** A channel's key in addresses and the picker: `twitch:<channel id>`. */
export const channelKey = (c: { platform: string; platformChannelId: string }) => `${c.platform.toLowerCase()}:${c.platformChannelId}`;

export type Eligible = {
  channel: PanelChannel;
  /** The owner's name for an account you edit; null for your own channel. */
  owner: string | null;
  /** Your grant on its owner; null for your own channel. */
  permissions: string[] | null;
  /** The owner's channel sets: what its active set and its schedules may use. */
  sets: { id: string; name: string }[];
};

type Data = Pick<MyChannelsQuery, 'myChannels' | 'mySets' | 'editorChannels' | 'editorSets' | 'editorOf'>;

/** The channels a pop-up lists: yours first, then those of the accounts you edit with its permission. */
export function eligibleChannels(data: Data | null | undefined, panel: ChannelPanel, me: string | undefined): Eligible[] {
  if (!data) return [];
  const setsOf = (owner: string, from: Data['mySets']) =>
    from.filter((s) => s.kind === 'CHANNEL' && s.owner?.id === owner).map((s) => ({ id: s.id, name: s.name }));
  const own = data.myChannels.map((channel) => ({ channel, owner: null, permissions: null, sets: setsOf(me ?? channel.account.id, data.mySets) }));
  const others = data.editorOf
    .filter((g) => canManage(g.permissions, panel))
    .flatMap((g) =>
      data.editorChannels
        .filter((c) => c.account.id === g.account.id)
        .map((channel) => ({ channel, owner: channel.account.displayName, permissions: [...g.permissions], sets: setsOf(g.account.id, data.editorSets) })),
    );
  return [...own, ...others];
}

/** The address that opens a pop-up on the dashboard, optionally on one channel or on an owner's first channel. */
export function channelPanelHref(panel: ChannelPanel, pick: { channel?: string; owner?: string } = {}): string {
  const q = new URLSearchParams({ panel });
  if (pick.channel) q.set('channel', pick.channel);
  else if (pick.owner) q.set('owner', pick.owner);
  return `${DASHBOARD}?${q}`;
}

/** The pop-up an address asks for (`?panel=`), and which channel to show first; null when it asks for none. */
export function panelFromUrl(search: URLSearchParams): { panel: ChannelPanel; channel: string | null; owner: string | null } | null {
  const panel = search.get('panel');
  if (panel !== 'settings' && panel !== 'schedules') return null;
  return { panel, channel: search.get('channel'), owner: search.get('owner') };
}

/** Which listed channel a pop-up opens on: the one asked for, else the owner's first, else the first. */
export function pickChannel(list: Eligible[], channel: string | null, owner: string | null): string | null {
  const hit = (channel && list.find((e) => channelKey(e.channel) === channel)) || (owner && list.find((e) => e.owner !== null && e.channel.account.id === owner));
  return hit ? channelKey(hit.channel) : list[0] ? channelKey(list[0].channel) : null;
}

/** Where the old /me/channels address goes: the dashboard's Channel settings pop-up, unless the query names another pop-up; the rest of the query kept. */
export function channelsRedirect(search: URLSearchParams): string {
  const q = new URLSearchParams(search);
  if (!panelFromUrl(q)) q.set('panel', 'settings');
  return `${DASHBOARD}?${q}`;
}
