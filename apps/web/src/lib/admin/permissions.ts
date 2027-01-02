// What each permission is called in the role editor, what it lets someone do (the tooltip), and
// the group it sits in. The names are the API's (crates/shared/src/permissions.rs); a test keeps
// this list and that file in step.

export type PermissionInfo = { key: string; label: string; hint: string };
export type PermissionGroup = { id: string; label: string; items: PermissionInfo[] };

const p = (key: string, label: string, hint: string): PermissionInfo => ({ key, label, hint });

export const PERMISSION_GROUPS: PermissionGroup[] = [
  {
    id: 'emotes',
    label: 'Emotes',
    items: [
      p('emotes.upload', 'Upload emotes', 'Upload new emotes. Granted to everyone through the User role; deny on a higher role to revoke it for members of that role.'),
      p('emotes.review', 'Review uploads', 'Approve or deny public listings in the review queue. A denied emote stays unlisted.'),
      p('emotes.review_personal', 'Review personal use', 'Decide which emotes can be personal emotes, shown wherever their owner chats. Unlocks the personal-use queue and the personal-use half of “Approve both”.'),
      p('emotes.edit_any', 'Edit any emote', "Edit the name, tags, flags, and visibility of any user’s emotes."),
      p('emotes.flags', 'Edit emote flags', 'Change visibility (including unlisting) and zero-width flags on any emote after review. The owner is notified when visibility changes.'),
      p('emotes.transfer', 'Transfer emotes', 'Transfer any emote directly to another account without confirmation. Both the previous and new owners are notified.'),
      p('emotes.merge', 'Merge emotes', 'Merge one emote into another, moving its set entries and redirecting links to the target. Both owners are notified. This can’t be undone.'),
      p('emotes.view_deleted', 'See deleted emotes', 'Open deleted emotes’ pages and find them in search with “Include deleted”. Everyone else never sees deleted emotes.'),
      p('emotes.restore', 'Restore deleted emotes', 'Bring a deleted emote back within 7 days, with its approvals and the sets that can still take it. The owner is notified.'),
      p('emotes.delete_any', 'Delete any emote', 'Delete any user’s emotes and remove them from all emote sets, also from the review queue.'),
      p('emotes.takedown', 'Take down emotes', 'Remove an emote everywhere it’s used and block the file from being re-uploaded.'),
      p('emotes.blocks_view', 'See blocked emote files', 'See the picture files that takedowns blocked from being uploaded as an emote.'),
      p('emotes.blocks_lift', 'Unblock emote files', 'Take a picture file off that list, so it can be uploaded again. Emotes that were taken down stay down.'),
      p('seasonal.review', 'Review seasonal versions', 'Approve, reject, change and keep links that make an emote the seasonal version of another, and manage emote families. Some links need a second moderator.'),
      p('seasons.manage', 'Manage seasons', 'Add, rename and retire seasons and set their dates for each year.'),
      p('review.settings', 'Edit review reasons', 'Manage preset reasons reviewers can pick when they deny or delete an upload.'),
    ],
  },
  {
    id: 'sets',
    label: 'Sets',
    items: [
      p('sets.edit_any', 'Edit any set', 'Everything in the finer set permissions: see hidden sets, edit entries, change visibility and capacity, delete any user’s emote sets, and make extra personal sets.'),
      p('sets.view_hidden', 'See hidden sets', 'Open unlisted and private emote sets and see them in lists. View only.'),
      p('sets.edit_entries', 'Edit entries in any set', 'Add, remove, and rename emotes in any user’s emote sets. Includes seeing hidden sets.'),
      p('sets.visibility', 'Change set visibility', 'Make any set public, unlisted, or private. Includes seeing hidden sets.'),
      p('sets.capacity', 'Change set capacity', 'Change how many emotes any set can hold, up to the staff limit. Your own sets keep your own limit. Includes seeing hidden sets.'),
      p('sets.delete', 'Delete any set', 'Delete any user’s emote sets that no channel shows, default and personal ones too (a personal set comes back empty). Includes seeing hidden sets.'),
      p('sets.personal', 'Make extra personal sets', 'Add up to 10 personal sets to your own account and to accounts below your highest role, next to the one everyone has. Putting emotes in someone else’s set needs Edit entries in any set.'),
      p('global_set.edit', 'Edit global sets', 'Manage the global emotes available in every channel, and make seasonal global sets.'),
      p('global_set.switch', 'Switch the global set', 'Pick which global set every channel shows, now or on a schedule.'),
      p('channels.manage_any', 'Pick channels’ active sets', 'Make any of a channel owner’s channel sets the active set of their channel, as the owner can. Never another account’s set.'),
    ],
  },
  {
    id: 'users',
    label: 'Users',
    items: [
      p('users.view', 'View users', 'Open user pages: linked accounts, restrictions, uploads, and roles.'),
      p('users.sessions', 'View sign-in sessions', 'View a user’s active sessions and last-used times. Session tokens are never shown.'),
      p('users.linked_accounts', 'View possible alts', 'See which accounts look like the same person’s, and the IP addresses an account was used from. Not part of any other permission.'),
      p('users.api_tokens', 'Manage API tokens', 'Create long-lasting API tokens for a user, and view and revoke them. Includes the three finer token permissions. The token is only ever shown to the user.'),
      p('users.api_tokens_view', 'View API tokens', 'See which API tokens staff made for a user, when they expire and when they were last used. Never the token itself.'),
      p('users.api_tokens_create', 'Create API tokens', 'Create long-lasting API tokens for a user. Includes viewing them.'),
      p('users.api_tokens_revoke', 'Revoke API tokens', 'Revoke a user’s staff-made API tokens. Includes viewing them.'),
      p('users.notes', 'Staff notes', 'Read, add, and delete staff-only notes on user accounts. Includes the three finer note permissions.'),
      p('users.notes_view', 'View staff notes', 'Read staff-only notes on user accounts.'),
      p('users.notes_add', 'Add staff notes', 'Write staff-only notes on user accounts. Includes reading them.'),
      p('users.notes_delete', 'Delete staff notes', 'Delete staff notes you wrote yourself. Includes reading them.'),
      p('users.message', 'Message users', 'Write a message to one or more accounts: in their inbox, as a banner or as a pop-up. Sent as cyex.tv or with your name.'),
      p('users.messages_view', 'View sent messages', 'See the messages staff sent, to whom, who has seen them, and who wrote each, also those sent as cyex.tv.'),
      p('users.messages_withdraw', 'Withdraw messages', 'Take a sent message back, so it disappears from inboxes, banners and pop-ups.'),
      p('accounts.view_private', 'View private profile tabs', 'Open another user’s Overview and Editors tabs, including each editor’s permissions. View only.'),
      p('users.restriction_history', 'View restriction history', 'View every restriction placed on and lifted from an account, with who did it and why.'),
      p('users.karma', 'View upload standing', 'View another user’s upload standing (karma) and its history.'),
      p('users.karma_reset', 'Reset upload standing', 'Reset a user’s upload standing to 0 points with no streak.'),
      p('standing.settings', 'Tune standing', 'Change the standing rules for everyone.'),
      p('slots.view', 'View emote slots', 'See how many emote slots everyone starts with and what subscribing adds.'),
      p('slots.manage', 'Change emote slots', 'Change the emote slots everyone starts with and what subscribing adds. Raises existing sets. Includes seeing the page.'),
      p('names.settings', 'Tune name rules', 'Switch scripts for emote names on and off.'),
      p('editors.manage_any', "Manage any user’s editors", "Add, edit, and remove editors on any user’s account on their behalf."),
      p('uploads.grant_instant', 'Grant instant approval', 'Give an account instant approval directly: its uploads skip review whatever its upload standing, which is paused meanwhile. The account is notified.'),
    ],
  },
  {
    id: 'developers',
    label: 'Developers',
    items: [
      p('apps.register', 'Register apps', 'Register developer apps that people sign in to with cyex.tv. Granted to everyone through the User role; deny on a higher role to revoke it for members of that role. Apps they already have keep working.'),
      p('apps.view', 'View developer apps', 'See every developer app with its owner, scopes and usage in numbers. Never who uses it.'),
      p('apps.scopes', 'Change app scopes', 'Give scopes to a developer app or take them away. The app’s owner is told. Includes seeing the apps.'),
      p('apps.revoke', 'Revoke developer apps', 'Revoke a developer app, which signs everyone out of it, and restore it. The app’s owner is told. Includes seeing the apps.'),
    ],
  },
  {
    id: 'moderation',
    label: 'Moderation',
    items: [
      p('users.restrict_uploads', 'Restrict uploads', 'Temporarily or permanently prevent a user from uploading emotes.'),
      p('users.restrict_tickets', 'Restrict reports', 'Temporarily or permanently prevent a user from filing reports and tickets.'),
      p('users.restrict_bug_reports', 'Restrict bug reports', 'Temporarily or permanently prevent a user from sending bug reports.'),
      p('users.block', 'Block accounts', 'Block a user from signing in and end all active sessions.'),
      p('users.restrict', 'All restrictions', 'Includes all moderation restrictions: restrict uploads, restrict reports, restrict bug reports, and block accounts.'),
      p('users.restrict_ips', 'Restrict IP addresses', 'Temporarily or permanently stop new accounts, uploads or all account use from an IP address. Includes seeing the addresses a user was seen on. Not part of any other permission.'),
      p('avatars.remove', 'Remove profile pictures', "Remove a user’s custom profile picture. Its file is deleted and the user gets a short note."),
      p('avatars.restrict', 'Restrict picture uploads', 'Temporarily or permanently prevent a user from uploading custom profile pictures.'),
      p('offline_screens.remove', 'Remove offline screens', 'Remove a user’s offline screen and block its file, or lift that block. The user gets a short note.'),
      p('offline_screens.restrict', 'Restrict offline screens', 'Temporarily or permanently prevent a user from uploading offline screens.'),
    ],
  },
  {
    id: 'reports',
    label: 'Tickets and reports',
    items: [
      p('reports.file', 'File reports', 'Report emotes and open tickets. Granted to everyone through the User role; deny on a higher role to revoke it for members of that role.'),
      p('reports.manage', 'Manage reports', 'View the report queue and dismiss or act on reports.'),
    ],
  },
  {
    id: 'bugs',
    label: 'Bug reports',
    items: [
      p('bugs.view', 'View bug reports', 'See the bug report queue and every report people sent. View only.'),
      p('bugs.manage', 'Manage bug reports', 'Assign bug reports, set their priority and mark them done or closed. Includes seeing them. The accounts holding it can be assigned reports.'),
    ],
  },
  {
    id: 'cosmetics',
    label: 'Cosmetics',
    items: [
      p('cosmetics.manage', 'Manage cosmetics', 'Upload pictures and create, edit, or delete badges and paints. Includes the three finer permissions below.'),
      p('cosmetics.badges', 'Create and edit badges', 'Upload badge pictures and create and edit badges. Not paints, and no deleting.'),
      p('cosmetics.paints', 'Create and edit paints', 'Use the paint studio, upload paint pictures, and create and edit paints. Not badges, and no deleting.'),
      p('cosmetics.delete', 'Delete cosmetics', 'Delete badges and paints. Creating and editing them needs Manage cosmetics.'),
      p('cosmetics.grant', 'Grant cosmetics', 'Grant and revoke badges and paints, and view cosmetic ownership.'),
      p('cosmetics.grant_all', 'Grant all cosmetics', 'Turn “All cosmetics” on or off for an account, giving it every badge and paint, including future ones.'),
      p('cosmetics.subscriber_rewards', 'Subscriber rewards', 'See the Subscribers page, and make, change, launch, and remove rewards of badges and paints for subscribed months.'),
      p('cosmetics.subscriber_run', 'Give subscriber rewards now', 'Run the subscriber rewards at once and push one reward to everyone who qualifies. Pushing a reward that is not live also needs Subscriber rewards.'),
      p('entitlements.view', 'View entitlements', 'View the entitlement graph showing how and by whom each cosmetic and role was granted.'),
    ],
  },
  {
    id: 'events',
    label: 'Events',
    items: [
      p('events.manage', 'Manage events', 'Everything in the finer event permissions: see, make, change, delete, and set gift goals for events and edit their emote sets.'),
      p('events.view', 'View events', 'See every event and its emote set. View only.'),
      p('events.edit', 'Edit events', 'Make and change events and edit their emote sets. Includes seeing events.'),
      p('events.delete', 'Delete events', 'Delete events nobody holds the set of. Includes seeing events.'),
      p('events.gift_goals', 'Edit gift goals', 'Set up, change, and delete an event’s gift goals. Includes seeing events.'),
      p('events.edit_held', 'Edit held event sets', 'Change an event set people already hold. Every holder sees the change in chat.'),
      p('events.grant', 'Grant event sets', 'Give event sets to people, and see who holds them.'),
      p('events.revoke', 'Revoke event sets', 'Take an event set back from someone.'),
    ],
  },
  {
    id: 'shop',
    label: 'Shop and billing',
    items: [
      p('shop.manage', 'Manage shop items', 'Create, edit, schedule, hide, and delete shop items. Also pauses the shop and sets its banner. Includes the finer item permissions and Shop status.'),
      p('shop.items_view', 'View shop items', 'See every shop item, hidden and scheduled ones too. View only.'),
      p('shop.items_edit', 'Edit shop items', 'Create, edit, schedule, and hide shop items. Includes seeing them.'),
      p('shop.items_delete', 'Delete shop items', 'Delete shop items. Includes seeing them.'),
      p('shop.items_arrange', 'Arrange the shop', 'Pick the large item on top and the order of the shelves and their items. Includes seeing them.'),
      p('shop.status', 'Shop status and banner', 'Pause and reopen the shop, and set the banner at the top of the shop page.'),
      p('shop.orders', 'View orders', 'View all orders, purchases and gifts. Refunding one needs Refund orders.'),
      p('shop.refund', 'Refund orders', 'Refund a paid shop order in full through the payment provider that took it. Its cosmetics are taken back. Not for your own purchases.'),
      p('billing.view', 'View billing', "View a user’s orders and payments without issuing refunds."),
      p('subscriptions.manage', 'View subscriptions', "View users’ subscriptions, their payments and subscription gifts. Giving time needs Give subscription time; refunding needs Refund subscription payments."),
      p('subscriptions.refund', 'Refund subscription payments', 'Refund a subscription payment in full through the payment provider. The subscription ends at once and doesn’t renew. Needs a permission that shows billing to find the payment. Not for your own purchases.'),
      p('subscriptions.grant', 'Give subscription time', 'Give subscription time without the payment step: days straight to an account, code batches that skip the checkout, campaigns that give days, and the days and price of shop items that come with some.'),
      p('codes.manage', 'Manage redeem codes', 'Create and disable redeem code batches. Includes the three finer code permissions.'),
      p('codes.view', 'View redeem codes', 'See redeem code batches and their codes. View only.'),
      p('codes.create', 'Create code batches', 'Create redeem code batches. Includes seeing batches and codes.'),
      p('codes.disable', 'Disable codes', 'Disable redeem code batches and single codes. Includes seeing batches and codes.'),
      p('codes.delete', 'Delete codes', 'Delete a disabled code batch for good, with its codes and the list of who used them. What people already got stays theirs. Not part of Manage redeem codes. Includes seeing batches and codes.'),
      p('codes.reveal', 'Reveal codes', 'See generated codes again in full in the batch panel (codes made since they are kept encrypted). Not part of Manage redeem codes. Audited.'),
      p('campaigns.manage', 'Manage campaigns', 'See, create, change, switch on and off, and remove campaigns that give a free subscription trial for something people did. Includes the three finer campaign permissions.'),
      p('campaigns.view', 'View campaigns', 'See campaigns and their triggers with how often they were used. View only.'),
      p('campaigns.edit', 'Edit campaigns', 'Create and change campaigns and their triggers, and switch them on and off. Includes seeing them.'),
      p('campaigns.delete', 'Delete campaigns', 'Delete campaigns and triggers nobody has used. Includes seeing them.'),
    ],
  },
  {
    id: 'roles',
    label: 'Roles',
    items: [
      p('roles.assign', 'Assign roles', 'Assign and remove roles ranked below your own without editing them.'),
      p('roles.manage', 'Manage roles', 'Create, edit, delete, assign, and remove roles ranked below your own, and edit the ones you hold. Locked roles are the owner’s. Includes Edit role limits and Run the AVIF backfill.'),
      p('roles.limits', 'Edit role limits', 'Change the rate limits of each role.'),
    ],
  },
  {
    id: 'system',
    label: 'System',
    items: [
      p('audit.view', 'View audit log', 'View all logged staff actions, including actor, target, and timestamp.'),
      p('site.backfill', 'Run the AVIF backfill', 'Start the job that makes AVIF copies of existing emotes.'),
      p('planner.view', 'View planner', 'Read team tasks, assignments and the roadmap.'),
      p('planner.manage', 'Manage planner', 'View, create, edit, assign and delete tasks.'),
      p('site.announce', 'Site announcements', 'Create, schedule, edit, and end site-wide announcement banners.'),
      p('stats.view', 'See statistics', 'Open the statistics page: growth, signed-in users and visitors per day, emotes, sets and channels. Money there also needs See money statistics or View orders.'),
      p('stats.money', 'See money statistics', 'See income per day on the statistics page, without opening orders. Also needs See statistics.'),
    ],
  },
];

const BY_KEY = new Map(PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => [i.key, i] as const)));

/** A permission the editor doesn't know yet (a newer API): its key, made readable. */
export function permissionInfo(key: string): PermissionInfo {
  const known = BY_KEY.get(key);
  if (known) return known;
  const action = key.split('.').slice(1).join('.') || key;
  const label = action.replace(/[._]+/g, ' ').trim();
  return { key, label: label.charAt(0).toUpperCase() + label.slice(1), hint: key };
}

export const permissionLabel = (key: string) => permissionInfo(key).label;

/**
 * The groups for a list of permission names from the API: every known group with the names the
 * API has, in order, and any names it doesn't know in an "Other" group at the end.
 */
export function groupsFor(available: string[]): PermissionGroup[] {
  const have = new Set(available);
  const out = PERMISSION_GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => have.has(i.key)) })).filter((g) => g.items.length);
  const other = available.filter((k) => !BY_KEY.has(k)).map(permissionInfo);
  if (other.length) out.push({ id: 'other', label: 'Other', items: other });
  return out;
}

/**
 * The groups narrowed to a search: every word must be in the permission's label, its hint, its
 * key or its group's name, in any order and any case. A group with nothing left is dropped.
 */
export function searchGroups(groups: PermissionGroup[], query: string): PermissionGroup[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return groups;
  return groups
    .map((g) => {
      const group = g.label.toLowerCase();
      const items = g.items.filter((i) => {
        const text = `${i.label} ${i.hint} ${i.key} ${i.key.replace(/[._]/g, ' ')} ${group}`.toLowerCase();
        return words.every((w) => text.includes(w));
      });
      return { ...g, items };
    })
    .filter((g) => g.items.length);
}

export type GroupState = 'all' | 'some' | 'none';

/** How much of a group is picked: drives its checkbox (checked, indeterminate, empty). */
export function groupState(group: PermissionGroup, picked: Iterable<string>): GroupState {
  const set = new Set(picked);
  const n = group.items.filter((i) => set.has(i.key)).length;
  return n === 0 ? 'none' : n === group.items.length ? 'all' : 'some';
}

/**
 * Clicking a group's checkbox: if any item you may change is off, it turns every one you may
 * change on; otherwise it turns them all off. Items you can't change stay as they are.
 */
export function toggleGroup(group: PermissionGroup, picked: string[], canChange: (key: string) => boolean): string[] {
  const set = new Set(picked);
  const on = group.items.some((i) => canChange(i.key) && !set.has(i.key));
  for (const i of group.items) {
    if (!canChange(i.key)) continue;
    if (on) set.add(i.key);
    else set.delete(i.key);
  }
  // Keep the API's order: group order, then anything else that was picked.
  const order = PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.key));
  return [...set].sort((a, b) => (order.indexOf(a) + 1 || 1e9) - (order.indexOf(b) + 1 || 1e9) || a.localeCompare(b));
}

/** Any of these opens the admin user pages (lookup and the account page); each part checks its own. */
export const USER_PAGE_PERMISSIONS = [
  'users.view',
  'users.restrict',
  'users.restrict_uploads',
  'users.restrict_tickets',
  'users.restrict_bug_reports',
  'users.block',
  'users.sessions',
  'users.linked_accounts',
  'users.restrict_ips',
  'users.api_tokens',
  'users.api_tokens_view',
  'users.api_tokens_create',
  'users.api_tokens_revoke',
  'users.notes',
  'users.notes_view',
  'users.notes_add',
  'users.notes_delete',
  'users.message',
  'users.messages_view',
  'users.restriction_history',
  'users.karma',
  'users.karma_reset',
  'editors.manage_any',
  'emotes.edit_any',
  'emotes.delete_any',
  'emotes.flags',
  'roles.manage',
  'roles.assign',
  'cosmetics.grant',
  'cosmetics.grant_all',
  'cosmetics.subscriber_rewards',
  'cosmetics.subscriber_run',
  'entitlements.view',
  'billing.view',
  'uploads.grant_instant',
  'avatars.remove',
  'avatars.restrict',
  'offline_screens.remove',
  'offline_screens.restrict',
];

/** Any one opens the Developer apps page (ADR 0100); none is part of another permission. */
export const APP_PERMISSIONS = ['apps.view', 'apps.scopes', 'apps.revoke'];

/** Any one opens the Offline screens page. */
export const OFFLINE_SCREEN_PERMISSIONS = ['offline_screens.remove', 'offline_screens.restrict'];

/** Each broad permission with its finer ones: any one opens the page (each action checks its own). */
export const EVENT_PERMISSIONS = ['events.manage', 'events.view', 'events.edit', 'events.delete', 'events.gift_goals', 'events.grant', 'events.revoke'];
export const ITEM_PERMISSIONS = ['shop.manage', 'shop.items_view', 'shop.items_edit', 'shop.items_delete', 'shop.items_arrange'];
export const CODE_PERMISSIONS = ['codes.manage', 'codes.view', 'codes.create', 'codes.disable', 'codes.reveal', 'codes.delete'];
export const CAMPAIGN_PERMISSIONS = ['campaigns.manage', 'campaigns.view', 'campaigns.edit', 'campaigns.delete'];
export const TOKEN_PERMISSIONS = ['users.api_tokens', 'users.api_tokens_view', 'users.api_tokens_create', 'users.api_tokens_revoke'];
