// Notification kinds in words: the groups Settings → Notifications and the filter on
// your profile's Notifications tab use, each kind's name and what it is about. The kinds are the API's
// (`myNotificationPrefs`, apps/api/src/site.rs); one the site doesn't know yet goes in Other.
// Pure, so it is tested.

export type KindInfo = { kind: string; label: string; hint: string };
export type KindGroup = { id: string; label: string; kinds: KindInfo[] };

const k = (kind: string, label: string, hint: string): KindInfo => ({ kind, label, hint });

export const KIND_GROUPS: KindGroup[] = [
  {
    id: 'review',
    label: 'Your uploads',
    kinds: [
      k('emote.approved', 'Reviewed', 'A moderator approved your upload for public listing, or denied that and kept it unlisted.'),
      k('emote.approvals_changed', 'Approvals changed', 'Staff changed where one of your emotes stands for listing or personal use.'),
      k('emote.visibility_changed', 'Visibility changed', 'Staff made one of your emotes public, unlisted or private. Always on.'),
      k('emote.failed', 'Failed', 'An emote you uploaded couldn’t be processed.'),
      k('emote.taken_down', 'Taken down', 'Staff removed one of your emotes from cyex.tv. Always on.'),
      k('emote.merged', 'Merged', 'Your emote was merged into another, or another was merged into yours.'),
      k('emote.restored', 'Restored', 'Staff restored a deleted emote of yours.'),
      k('emote.import_finished', 'Import finished', 'Bringing in your emotes from 7TV, BTTV or FFZ is done.'),
      k('seasonal_link.approved', 'Seasonal version approved', 'Your upload is now shown as the seasonal version of another emote.'),
      k('seasonal_link.rejected', 'Seasonal version rejected', 'Your upload stays a normal emote; it isn’t shown as a seasonal version. Your standing is not affected.'),
      k('account.instant_approval', 'Instant approval', 'Staff turned instant approval for your uploads on or off.'),
    ],
  },
  {
    id: 'transfers',
    label: 'Transfers',
    kinds: [
      k('emote.transfer_requested', 'Requests', 'Someone requested to transfer your emote. Retired; only cyex.tv staff can transfer emotes.'),
      k('emote.transferred', 'Completed', 'An emote was transferred to or from your account.'),
      k('emote.transfer_declined', 'Declined', 'A transfer request you sent was declined. Retired.'),
      k('emote.transfer_cancelled', 'Withdrawn', 'A transfer request you sent or received was withdrawn.'),
    ],
  },
  {
    id: 'editors',
    label: 'Editors',
    kinds: [
      k('editor.added', 'Added', 'You were added as an editor, or someone was added as yours. Always on.'),
      k('editor.changed', 'Updated', 'An editor’s permissions were updated. Always on.'),
      k('editor.removed', 'Removed', 'An editor was removed. Always on.'),
      k('set.editor_added', 'Set editor added', 'Someone may edit one of your sets, or you one of theirs. Always on.'),
    ],
  },
  {
    id: 'cosmetics',
    label: 'Cosmetics',
    kinds: [
      k('cosmetic.granted', 'New badge or paint', 'You received a badge or paint from a purchase, code, your subscription, or staff.'),
      k('cosmetic.revoked', 'Removed', 'A badge or paint was removed from your account, such as after a refund.'),
      k('account.cosmetics_changed', 'Changed by staff', 'Staff changed the badge, paint or name font your account shows.'),
      k('order.sold_out', 'Sold out', 'An item had sold out before your payment arrived, and its price goes back. Always on.'),
      k('event_set.earned', 'Event set earned', 'You earned an event set, such as from a claim, a code, or staff.'),
      k('event_set.revoked', 'Event set taken back', 'Staff took back an event set you had.'),
      k('account.identity_linked', 'Platform linked', 'A platform was linked to your account and can sign in to it. Always on.'),
      k('account.identity_unlinked', 'Platform unlinked', 'A platform was unlinked from your account. Always on.'),
      k('account.api_token_added', 'API token from staff', 'Staff created an API token for your account. Always on.'),
      k('account.api_token_revoked', 'API token revoked', 'Staff revoked an API token they made for your account. Always on.'),
      k('account.avatar_removed', 'Profile picture removed', 'Staff removed your custom profile picture. Always on.'),
      k('account.offline_screen_removed', 'Offline screen removed', 'Staff removed your offline screen. Always on.'),
      k('account.uploads_stopped', 'Uploads stopped', 'Staff stopped you uploading emotes, profile pictures or offline screens. Always on.'),
      k('role.assigned', 'Role given', 'Staff gave you a role. Always on.'),
      k('role.unassigned', 'Role taken', 'Staff took a role from you. Always on.'),
      k('channel.active_set_changed', 'Channel’s set changed', 'Staff changed the set one of your channels shows, or that set left the channel. Always on.'),
    ],
  },
  {
    id: 'subscription',
    label: 'Subscription',
    kinds: [
      k('subscription.gift_received', 'Gift received', 'Someone gave you a subscription, or you got an anonymous gift.'),
      k('subscription.gift_revoked', 'Gift taken back', 'A gifted subscription was taken back after a refund.'),
      k('subscription.days_added', 'Days from the shop', 'A shop item you bought or were given came with subscription days.'),
      k('subscription.days_removed', 'Shop days taken back', 'Subscription days from a shop item were taken back after a refund.'),
    ],
  },
  {
    id: 'site',
    label: 'Site',
    kinds: [
      k('site.announcement', 'Site news', 'Announcements from cyex.tv staff, shown in your inbox.'),
      k('staff.message', 'Messages from staff', 'cyex.tv staff wrote to you. Always on.'),
    ],
  },
  {
    id: 'developers',
    label: 'Developers',
    kinds: [
      k('webhook.disabled', 'Webhook turned off', 'A channel webhook was turned off after too many failed deliveries. Always on.'),
      k('developer_app.revoked', 'App revoked', 'Staff revoked an app you registered. Always on.'),
      k('developer_app.restored', 'App restored', 'Staff restored an app of yours. Always on.'),
      k('developer_app.scopes_changed', 'App scopes changed', 'Staff changed what an app of yours may do. Always on.'),
    ],
  },
];

/**
 * Kinds nothing sends any more: editors can't ask for a transfer (ADR 0014, amendment
 * 2026/11/22), and no upload is rejected outright (ADR 0113). Old ones still read as words and
 * filter under their group; Settings has no switch for them.
 */
export const RETIRED_KINDS: ReadonlySet<string> = new Set(['emote.transfer_requested', 'emote.transfer_declined', 'emote.rejected']);

const GROUP_OF = new Map([['emote.rejected', 'review'], ...KIND_GROUPS.flatMap((g) => g.kinds.map((i) => [i.kind, g.id] as const))] as [string, string][]);
const INFO = new Map(KIND_GROUPS.flatMap((g) => g.kinds.map((i) => [i.kind, i] as const)));

/** A kind's words; an unknown kind gets its own name. */
export function kindInfo(kind: string): KindInfo {
  return INFO.get(kind) ?? { kind, label: kind, hint: kind };
}

/** The group a kind is filtered under: one of KIND_GROUPS, or `other`. */
export function groupOf(kind: string): string {
  return GROUP_OF.get(kind) ?? 'other';
}

export type Pref = { kind: string; notify: boolean; toast: boolean; required: boolean };

/** The API's preferences in the site's groups and order; kinds it doesn't know go in Other, retired ones nowhere. */
export function groupPrefs(prefs: readonly Pref[]): { id: string; label: string; items: (Pref & KindInfo)[] }[] {
  prefs = prefs.filter((p) => !RETIRED_KINDS.has(p.kind));
  const by = new Map(prefs.map((p) => [p.kind, p]));
  const out = KIND_GROUPS.map((g) => ({
    id: g.id,
    label: g.label,
    items: g.kinds.flatMap((i) => {
      const p = by.get(i.kind);
      return p ? [{ ...i, ...p }] : [];
    }),
  })).filter((g) => g.items.length);
  const other = prefs.filter((p) => !INFO.has(p.kind)).map((p) => ({ ...kindInfo(p.kind), ...p }));
  if (other.length) out.push({ id: 'other', label: 'Other', items: other });
  return out;
}

/** A category's switch for one column: every switch in it on, off, some of each, or none to change. */
export type GroupState = 'on' | 'off' | 'mixed' | 'none';
export type PrefColumn = 'notify' | 'toast';

/** The switches of a category one column can change: Notify skips the always-on kinds, Pop up those that don't notify. */
function changeable(items: readonly Pref[], what: PrefColumn): Pref[] {
  return items.filter((p) => (what === 'notify' ? !p.required : p.notify));
}

/** Where a category's switch for `what` stands. */
export function groupState(items: readonly Pref[], what: PrefColumn): GroupState {
  const list = changeable(items, what);
  if (!list.length) return 'none';
  const on = list.filter((p) => p[what]).length;
  return on === list.length ? 'on' : on === 0 ? 'off' : 'mixed';
}

/**
 * What turning a category's switch for `what` sends, in one request: on unless it is all on
 * (so a mixed category turns all on), and only the kinds that change.
 */
export function groupChange(items: readonly Pref[], what: PrefColumn): { kind: string; notify: boolean; toast: boolean }[] {
  const want = groupState(items, what) !== 'on';
  return changeable(items, what)
    .filter((p) => p[what] !== want)
    .map((p) => ({ kind: p.kind, notify: what === 'notify' ? want : p.notify, toast: what === 'toast' ? want : p.toast }));
}

/** The filter chips for a list: All, then each group that has notifications, with its count. */
export function filterChips(kinds: readonly string[]): { id: string; label: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const kind of kinds) counts.set(groupOf(kind), (counts.get(groupOf(kind)) ?? 0) + 1);
  const chips = [{ id: 'all', label: 'All', count: kinds.length }];
  for (const g of KIND_GROUPS) if (counts.get(g.id)) chips.push({ id: g.id, label: g.label, count: counts.get(g.id)! });
  if (counts.get('other')) chips.push({ id: 'other', label: 'Other', count: counts.get('other')! });
  return chips;
}
