// The Channel dashboard's Active sets card: its capacity line and its Add platform menu. Pure, so it is tested.
import { count } from '$lib/format';

/** "999.969 slots open", "1 slot open" (owner, 2026/12/22: open, not free). Never below 0. */
export function slotsOpen(capacity: number, used: number): string {
  const n = Math.max(0, capacity - used);
  return `${count(n)} ${n === 1 ? 'slot' : 'slots'} open`;
}

export type LinkPlatform = { id: 'TWITCH' | 'KICK' | 'DISCORD'; slug: 'twitch' | 'kick' | 'discord'; name: string };

/** The platforms you can link, in the owner's order (owner, 2026/12/22: Twitch, Kick, Discord). */
export const LINK_PLATFORMS: LinkPlatform[] = [
  { id: 'TWITCH', slug: 'twitch', name: 'Twitch' },
  { id: 'KICK', slug: 'kick', name: 'Kick' },
  { id: 'DISCORD', slug: 'discord', name: 'Discord' },
];

/**
 * What Add platform offers: every platform not linked yet. Discord (sign-in only, no channel) only
 * once the server has it set up, as in Settings → Account.
 */
export function unlinkedPlatforms(linked: readonly { platform: string }[], discordReady: boolean): LinkPlatform[] {
  return LINK_PLATFORMS.filter((p) => !linked.some((i) => i.platform === p.id) && (p.id !== 'DISCORD' || discordReady));
}
