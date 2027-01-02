// The admin sections, once: the rail (AdminShell) and the overview's index are both made from
// this list, so a section never shows in one and not the other. Each section says which
// permissions open it; `count` names the number the rail and the overview show beside it.
import type { IconName } from '$lib/components/Icon.svelte';
import type { RailGroup } from '$lib/shell/rail';
import { markCurrent } from '$lib/shell/rail';
import { APP_PERMISSIONS, CAMPAIGN_PERMISSIONS, CODE_PERMISSIONS, EVENT_PERMISSIONS, ITEM_PERMISSIONS, OFFLINE_SCREEN_PERMISSIONS, USER_PAGE_PERMISSIONS } from '../permissions';

export type CountKey = 'review' | 'seasonal' | 'reports' | 'screens' | 'bugs' | 'items' | 'orders' | 'codes';
export type Counts = Partial<Record<CountKey, number>>;
export type Section = {
  href: string;
  label: string;
  icon: IconName;
  /** One line for the overview's index. */
  text: string;
  /** Any one of these opens it. */
  any: string[];
  count?: CountKey;
  /** Open tickets: a number above 0 here waits for someone. */
  urgent?: boolean;
};
export type SectionGroup = { label: string; icon: IconName; items: Section[] };

const TICKETS = ['emotes.review', 'emotes.takedown', 'reports.manage'];
const SUBSCRIBER = ['cosmetics.subscriber_rewards', 'cosmetics.subscriber_run'];
const COSMETICS = ['cosmetics.manage', 'cosmetics.delete', 'cosmetics.grant'];

export const SECTIONS: SectionGroup[] = [
  {
    label: 'Tickets',
    icon: 'ticket',
    items: [
      { href: '/admin/review', label: 'Review', icon: 'inbox', text: 'Pending emote uploads, subscribers first.', any: ['emotes.review', 'emotes.review_personal'], count: 'review', urgent: true },
      { href: '/admin/review/seasonal', label: 'Seasonal links', icon: 'link', text: 'Links that make an emote the seasonal version of another. Approve, reject, keep or pull them.', any: ['seasonal.review'], count: 'seasonal', urgent: true },
      { href: '/admin/reports', label: 'Reports', icon: 'flag', text: 'Open reports grouped by emote. Dismiss or take down.', any: TICKETS, count: 'reports', urgent: true },
      { href: '/admin/blocked-files', label: 'Blocked files', icon: 'ban', text: 'Picture files that takedowns blocked from being uploaded again.', any: ['emotes.blocks_view'] },
      { href: '/admin/offline-screens', label: 'Offline screens', icon: 'tv', text: 'New, reported and removed offline screens. Remove them or stop uploads.', any: OFFLINE_SCREEN_PERMISSIONS, count: 'screens', urgent: true },
      { href: '/admin/bugs', label: 'Bug reports', icon: 'bug', text: 'Bugs people reported. Assign, prioritise and close them.', any: ['bugs.view', 'bugs.manage'], count: 'bugs', urgent: true },
    ],
  },
  {
    label: 'Cosmetics',
    icon: 'palette',
    items: [
      { href: '/admin/cosmetics/paints', label: 'Paints', icon: 'brush', text: 'Create, edit, grant, and revoke name paints.', any: [...COSMETICS, 'cosmetics.paints'] },
      { href: '/admin/cosmetics/badges', label: 'Badges', icon: 'badge', text: 'Create, edit, grant, and revoke chat badges.', any: [...COSMETICS, 'cosmetics.badges'] },
      { href: '/admin/cosmetics/subscribers', label: 'Subscribers', icon: 'sparkles', text: 'Bundle badges and paints into rewards for subscribed months and give them out.', any: SUBSCRIBER },
      { href: '/admin/cosmetics/owners', label: 'Owners', icon: 'users', text: 'View badge and paint ownership history.', any: ['cosmetics.grant'] },
    ],
  },
  {
    label: 'Events',
    icon: 'sparkles',
    items: [
      { href: '/admin/events', label: 'Events', icon: 'sparkles', text: 'Make events, fill their emote sets, and give or take back earned sets.', any: EVENT_PERMISSIONS },
      { href: '/admin/global-sets', label: 'Global sets', icon: 'layers', text: 'Choose and schedule which global emote set is active.', any: ['global_set.edit', 'global_set.switch'] },
      { href: '/admin/seasons', label: 'Seasons', icon: 'calendar', text: 'Add, rename and retire seasons, and set their dates for each year.', any: ['seasons.manage'] },
    ],
  },
  {
    label: 'Shop',
    icon: 'shopping-bag',
    items: [
      { href: '/admin/shop/items', label: 'Items', icon: 'tag', text: 'Manage prices, sale schedules, and stock.', any: ITEM_PERMISSIONS, count: 'items' },
      { href: '/admin/shop/orders', label: 'Orders', icon: 'list', text: 'View purchases and gifts, and issue refunds (with Refund orders).', any: ['shop.orders'], count: 'orders' },
      { href: '/admin/shop/status', label: 'Status', icon: 'pause', text: 'Pause the shop, and set the banner at the top of the shop page.', any: ['shop.manage', 'shop.status'] },
      { href: '/admin/shop/codes', label: 'Codes', icon: 'key', text: 'Create, distribute, and disable redeem code batches.', any: CODE_PERMISSIONS, count: 'codes' },
      { href: '/admin/campaigns', label: 'Campaigns', icon: 'gift', text: 'Give people a free subscription trial for something they did, like importing their emotes.', any: CAMPAIGN_PERMISSIONS },
    ],
  },
  {
    label: 'People',
    icon: 'users',
    items: [
      { href: '/admin/users', label: 'Users', icon: 'users', text: 'Look up an account: restrictions, roles, billing, and staff notes.', any: USER_PAGE_PERMISSIONS },
      { href: '/admin/messages', label: 'Messages', icon: 'bell', text: 'Write to accounts, and see what was sent and who has seen it.', any: ['users.message', 'users.messages_view'] },
      { href: '/admin/roles', label: 'Roles', icon: 'key', text: 'Manage permissions and limits by role.', any: ['roles.manage', 'roles.limits', 'roles.assign'] },
      { href: '/admin/standing', label: 'Standing', icon: 'sliders', text: 'Tune upload standing for everyone: instant approval, points, gains and losses.', any: ['standing.settings'] },
      { href: '/admin/slots', label: 'Emote slots', icon: 'layers', text: 'Set how many emotes channel sets hold, and what subscribing adds.', any: ['slots.view', 'slots.manage'] },
      { href: '/admin/names', label: 'Name rules', icon: 'pencil', text: 'Switch scripts for new emote names on and off.', any: ['names.settings'] },
      { href: '/admin/grants', label: 'Bulk grant', icon: 'user-plus', text: 'Grant a badge, paint, or role to multiple accounts at once.', any: ['cosmetics.grant', 'roles.assign', 'roles.manage'] },
      { href: '/admin/entitlements', label: 'Entitlement graph', icon: 'network', text: 'Trace how and by whom badges, paints, and roles were granted.', any: ['entitlements.view', 'cosmetics.grant'] },
    ],
  },
  {
    label: 'System',
    icon: 'settings',
    items: [
      { href: '/admin/planner', label: 'Planner', icon: 'calendar', text: 'Team tasks, deadlines and roadmap.', any: ['planner.view', 'planner.manage'] },
      { href: '/admin/apps', label: 'Developer apps', icon: 'grid', text: 'Apps people sign in to with cyex.tv: usage, scopes, and revoking them.', any: APP_PERMISSIONS },
      { href: '/admin/stats', label: 'Statistics', icon: 'trending', text: 'Growth over time: users, visitors, emotes, sets and channels.', any: ['stats.view'] },
      { href: '/admin/announcements', label: 'Announcements', icon: 'message-square', text: 'Manage site-wide announcement banners.', any: ['site.announce'] },
      { href: '/admin/audit', label: 'Audit log', icon: 'scroll', text: 'All logged staff actions, newest first.', any: ['audit.view'] },
    ],
  },
];

/** The groups with only the sections `can` opens; empty groups drop out. */
export function visibleSections(can: (p: string) => boolean): SectionGroup[] {
  return SECTIONS.map((g) => ({ ...g, items: g.items.filter((s) => s.any.some(can)) })).filter((g) => g.items.length);
}

/** The rail: Overview, then a collapsible group per area, the current row marked. */
export function adminRail(can: (p: string) => boolean, counts: Counts, path: string): RailGroup[] {
  const groups: RailGroup[] = [
    { items: [{ href: '/admin', label: 'Overview', icon: 'gauge' }] },
    ...visibleSections(can).map((g) => ({
      toggle: { label: g.label, icon: g.icon },
      items: g.items.map((s) => ({ href: s.href, label: s.label, icon: s.icon, count: s.count ? counts[s.count] : undefined })),
    })),
  ];
  return markCurrent(groups, path, ['/admin']);
}

/** The section a path belongs to (the phone menu button names it). */
export function sectionFor(path: string): Section | null {
  let best: Section | null = null;
  for (const g of SECTIONS)
    for (const s of g.items)
      if ((path === s.href || path.startsWith(`${s.href}/`)) && (!best || s.href.length > best.href.length)) best = s;
  return best;
}
