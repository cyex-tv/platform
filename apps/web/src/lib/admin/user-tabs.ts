// The tabs of one account's admin page (?s=). Roles and cosmetics are one tab, "Access": what the
// account may do and what it holds; their old addresses (?s=roles, ?s=cosmetics) still open it,
// scrolled to that part. Billing (orders, subscriptions, payments, gifts) is a tab of its own, only
// for those who may see it (billing.view or shop.orders). Pure, so it is tested.

export type UserTabId = 'overview' | 'moderation' | 'access' | 'billing' | 'content' | 'activity';
/** The parts of the Access tab, each with its own anchor (and its old ?s= address). */
export const ACCESS_PARTS = ['roles', 'cosmetics'] as const;
export type AccessPart = (typeof ACCESS_PARTS)[number];

/** What this viewer may see, by part. */
export type UserParts = { moderation: boolean; roles: boolean; cosmetics: boolean; billing: boolean; content: boolean; activity: boolean };

const TABS: { id: UserTabId; label: string; icon: 'circle-user' | 'shield' | 'key' | 'shopping-bag' | 'folder' | 'activity' }[] = [
  { id: 'overview', label: 'Overview', icon: 'circle-user' },
  { id: 'moderation', label: 'Moderation', icon: 'shield' },
  { id: 'access', label: 'Access', icon: 'key' },
  { id: 'billing', label: 'Billing', icon: 'shopping-bag' },
  { id: 'content', label: 'Content', icon: 'folder' },
  { id: 'activity', label: 'Activity', icon: 'activity' },
];

/** The tabs this viewer has something in, in order. Overview is always there. */
export function userTabs(parts: UserParts) {
  const show: Record<UserTabId, boolean> = {
    overview: true,
    moderation: parts.moderation,
    access: parts.roles || parts.cosmetics,
    billing: parts.billing,
    content: parts.content,
    activity: parts.activity,
  };
  return TABS.filter((t) => show[t.id]);
}

/** The Access parts this viewer has, in order. */
export function accessParts(parts: UserParts): AccessPart[] {
  return ACCESS_PARTS.filter((p) => parts[p]);
}

/**
 * The tab an address asks for, and the part of it to scroll to: `?s=roles` is the Access tab at
 * its roles part. Something unknown, or a tab this viewer lacks, is the first tab.
 */
export function resolveSection(asked: string | null, parts: UserParts): { tab: UserTabId; part: AccessPart | null } {
  const tabs = userTabs(parts).map((t) => t.id);
  const first = tabs[0] ?? 'overview';
  if (!asked) return { tab: first, part: null };
  if ((ACCESS_PARTS as readonly string[]).includes(asked)) {
    return parts[asked as AccessPart] ? { tab: 'access', part: asked as AccessPart } : { tab: first, part: null };
  }
  return tabs.includes(asked as UserTabId) ? { tab: asked as UserTabId, part: null } : { tab: first, part: null };
}

/** Every `?s=` value that opens something for this viewer: the tabs and the old part addresses. */
export function knownSections(parts: UserParts): string[] {
  return [...userTabs(parts).map((t) => t.id), ...accessParts(parts)];
}
