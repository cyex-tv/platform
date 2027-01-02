//! Permission names (ADR 0010). Handlers name the one they need; roles hold sets of them.

pub const EMOTES_REVIEW: &str = "emotes.review";
pub const EMOTES_TAKEDOWN: &str = "emotes.takedown";
pub const EMOTES_EDIT_ANY: &str = "emotes.edit_any";
pub const SETS_EDIT_ANY: &str = "sets.edit_any";
pub const GLOBAL_SET_EDIT: &str = "global_set.edit";
pub const USERS_VIEW: &str = "users.view";
pub const USERS_RESTRICT: &str = "users.restrict";
pub const ROLES_MANAGE: &str = "roles.manage";
pub const AUDIT_VIEW: &str = "audit.view";
/// Create, change and delete chat badges, paints and their images (ADR 0015).
pub const COSMETICS_MANAGE: &str = "cosmetics.manage";
/// Grant and revoke cosmetics, and read who owns what (ADR 0015).
pub const COSMETICS_GRANT: &str = "cosmetics.grant";
/// Create, change and delete shop items (ADR 0016).
pub const SHOP_MANAGE: &str = "shop.manage";
/// See every order (ADR 0016). Refunding one is `shop.refund`.
pub const SHOP_ORDERS: &str = "shop.orders";
/// Refund a one-time shop order (ADR 0016): the provider is asked for a full refund and the
/// cosmetics are taken back. Audited.
pub const SHOP_REFUND: &str = "shop.refund";
/// Refund a payment of the renewing subscription (ADR 0049): Polar is asked for a full refund,
/// and its webhook ends the subscription at once. Audited.
pub const SUBSCRIPTIONS_REFUND: &str = "subscriptions.refund";
/// Make and disable redeem code batches (ADR 0016).
pub const CODES_MANAGE: &str = "codes.manage";
/// Make, change and end events and edit their event sets (ADR 0044). Audited.
pub const EVENTS_MANAGE: &str = "events.manage";
/// Give and take back event sets, and see who holds them (ADR 0044). Audited.
pub const EVENTS_GRANT: &str = "events.grant";
/// Change an event set people already hold (ADR 0044): every holder sees the change in chat.
/// Needs `events.manage` as well. Audited.
pub const EVENTS_EDIT_HELD: &str = "events.edit_held";
/// Take an event set back from an account (ADR 0044). Audited.
pub const EVENTS_REVOKE: &str = "events.revoke";
/// Pick the active global set, now or by a schedule (ADR 0045). Editing global sets and making
/// new ones stays `global_set.edit`. Audited.
pub const GLOBAL_SET_SWITCH: &str = "global_set.switch";

// Finer permissions (ADR 0010, amendment 2026/11/19). Each one is a narrower way to do part of
// what an older, broader permission does; the broad one keeps working.

/// Give and take away roles below your own, without editing roles (`roles.manage` does both).
pub const ROLES_ASSIGN: &str = "roles.assign";
/// See and resolve reports (`emotes.review` and `emotes.takedown` still see them too).
pub const REPORTS_MANAGE: &str = "reports.manage";
/// Stop an account from uploading, for a time or for good (part of `users.restrict`).
pub const USERS_RESTRICT_UPLOADS: &str = "users.restrict_uploads";
/// Stop an account from filing reports and tickets (part of `users.restrict`).
pub const USERS_RESTRICT_TICKETS: &str = "users.restrict_tickets";
/// Stop an account from filing bug reports, for a time or for good (part of `users.restrict`,
/// ADR 0062).
pub const USERS_RESTRICT_BUG_REPORTS: &str = "users.restrict_bug_reports";
/// Block an account outright: no sign-in, sessions ended (part of `users.restrict`).
pub const USERS_BLOCK: &str = "users.block";
/// See where an account is signed in.
pub const USERS_SESSIONS: &str = "users.sessions";
/// Make, see and revoke long-lasting API tokens for accounts (ADR 0091). Never shows a token.
pub const USERS_API_TOKENS: &str = "users.api_tokens";
/// See which accounts look like the same person's, and the IP addresses an account was used from
/// (ADR 0097). Part of no other permission; no role gets it by a migration.
pub const USERS_LINKED_ACCOUNTS: &str = "users.linked_accounts";
/// Restrict IP addresses, for good or until a time, and lift that; also sees an account's
/// addresses (ADR 0097). Part of no other permission (`users.restrict` neither); no role gets it
/// by a migration. Audited.
pub const USERS_RESTRICT_IPS: &str = "users.restrict_ips";
/// Read and write staff notes on accounts.
pub const USERS_NOTES: &str = "users.notes";
/// See how an account's cosmetics and roles were given (the entitlement graph).
pub const ENTITLEMENTS_VIEW: &str = "entitlements.view";
/// See an account's orders and payments. Refunds are `shop.refund` and `subscriptions.refund`.
pub const BILLING_VIEW: &str = "billing.view";
/// See and change subscriptions.
pub const SUBSCRIPTIONS_MANAGE: &str = "subscriptions.manage";
/// Give subscription time without Polar's checkout (ADR 0055): days straight to an account, and
/// code batches whose codes skip the checkout. Audited.
pub const SUBSCRIPTIONS_GRANT: &str = "subscriptions.grant";
/// Make, change, switch on and off and remove campaigns (ADR 0056): rewards such as a free
/// trial for accounts that did something. Audited.
pub const CAMPAIGNS_MANAGE: &str = "campaigns.manage";
/// Delete any account's emote, as its owner can (`emotes.edit_any` already renames, retags and
/// changes the flags and visibility of anyone's emotes). Audited.
pub const EMOTES_DELETE_ANY: &str = "emotes.delete_any";
/// Change any emote's flags after review (ADR 0024): its visibility (off the listings, private)
/// and zero-width, without its name or tags. Audited; the owner is told of a visibility change.
pub const EMOTES_FLAGS: &str = "emotes.flags";
/// Approve or deny an emote's personal use (ADR 0039): the personal queue, and the personal-use
/// part of Approve both. Audited; the owner is told.
pub const EMOTES_REVIEW_PERSONAL: &str = "emotes.review_personal";
/// Give any emote to another account directly (ADR 0039). Nobody else can move an emote, its
/// owner included. Audited; the old and the new owner are told.
pub const EMOTES_TRANSFER: &str = "emotes.transfer";
/// Merge one emote into another (ADR 0040): every set membership of the source moves to the
/// target and the source is retired, its ID answering the target. Audited; both owners are told.
pub const EMOTES_MERGE: &str = "emotes.merge";
/// See deleted emotes: open a deleted emote's page (when and, with `audit.view` or
/// `emotes.review`, by whom it was deleted) and find deleted emotes in search when asking for
/// them (`includeDeleted`). Everyone else never sees a deleted emote.
pub const EMOTES_VIEW_DELETED: &str = "emotes.view_deleted";
/// Restore a deleted emote within [`RESTORE_DAYS`] of its deletion, with its approvals and the
/// set memberships that can still take it back. Not a merged emote. Audited; the owner is told.
pub const EMOTES_RESTORE: &str = "emotes.restore";
/// See the picture files a takedown blocked from being uploaded as an emote.
pub const EMOTES_BLOCKS_VIEW: &str = "emotes.blocks_view";
/// Take a picture file off that list again, so it can be uploaded. Audited.
pub const EMOTES_BLOCKS_LIFT: &str = "emotes.blocks_lift";
/// How long after its deletion an emote can be restored.
pub const RESTORE_DAYS: i64 = 7;
/// Add, change and remove any account's editors on its behalf, as its owner can. Audited.
pub const EDITORS_MANAGE_ANY: &str = "editors.manage_any";
/// Change the review queue's ready reject reasons. Audited.
pub const REVIEW_SETTINGS: &str = "review.settings";
pub const PLANNER_VIEW: &str = "planner.view";
pub const PLANNER_MANAGE: &str = "planner.manage";

/// Set, change and end the site announcement under the header. Audited.
pub const SITE_ANNOUNCE: &str = "site.announce";
/// Give an account instant approval directly (ADR 0041, amendment 2): its uploads skip review
/// whatever its karma, which is paused meanwhile. Audited; the account is told.
pub const UPLOADS_GRANT_INSTANT: &str = "uploads.grant_instant";
/// Pick any channel's active set among its owner's channel sets, as the owner can (ADR 0048).
/// Never another account's set. Audited.
pub const CHANNELS_MANAGE_ANY: &str = "channels.manage_any";

// Staff permissions of their own (ADR 0010, amendment 2026/11/30): each ability staff had
// through a broader permission is now one a role switches on or off by itself. A migration gave
// each to every role that had the ability before, so nobody lost anything.

/// See someone else's private profile tabs: their Overview and their Editors with each editor's
/// permissions, read-only (`editors.manage_any` changes them).
pub const ACCOUNTS_VIEW_PRIVATE: &str = "accounts.view_private";
/// Turn an account's "all cosmetics" flag on or off (every badge and paint, later ones too).
/// Audited.
pub const COSMETICS_GRANT_ALL: &str = "cosmetics.grant_all";
/// See the subscriber rewards (ADR 0050) and create, edit, launch and remove them.
pub const COSMETICS_SUBSCRIBER_REWARDS: &str = "cosmetics.subscriber_rewards";
/// Give subscriber rewards at once: "Run now" (everything pending) and "Push now" (one reward).
pub const COSMETICS_SUBSCRIBER_RUN: &str = "cosmetics.subscriber_run";
/// See an account's restriction history: every hold placed and lifted, by whom and why.
pub const USERS_RESTRICTION_HISTORY: &str = "users.restriction_history";
/// See someone else's upload standing (karma, ADR 0041) and its history.
pub const USERS_KARMA: &str = "users.karma";
/// Reset someone's upload standing to nothing. Audited.
pub const USERS_KARMA_RESET: &str = "users.karma_reset";
/// Tune uploader standing for everyone (ADR 0070): the points for instant approval, the floor,
/// what approvals add and what denials, removals and time take. Audited.
pub const STANDING_SETTINGS: &str = "standing.settings";
/// See the emote slots page (ADR 0103) and what a change would raise.
pub const SLOTS_VIEW: &str = "slots.view";
/// Change how many emote slots everyone starts with and what subscribed months add (ADR 0103).
/// Raises existing sets. Audited.
pub const SLOTS_MANAGE: &str = "slots.manage";
/// Switch scripts on and off for new emote names (ADR 0071). Audited.
pub const NAMES_SETTINGS: &str = "names.settings";
/// See the statistics page (ADR 0072): growth, signed-in accounts and visitors per day, emotes
/// and where they are in sets and channels. Money figures there also need `shop.orders`.
pub const STATS_VIEW: &str = "stats.view";

// Finer permissions (ADR 0010, amendment 2026/12/04). Seven broad staff permissions are split the
// same way as before: each finer one is a narrower part of what the broad one does, and the broad
// one keeps working. A finer write permission also passes the read check of its own area. A
// migration gave each finer one to every role that names the broad one.

/// See redeem code batches and their codes (`codes.manage` still does; so do `codes.create` and
/// `codes.disable`).
pub const CODES_VIEW: &str = "codes.view";
/// Make a redeem code batch (part of `codes.manage`). Batches whose codes skip the checkout still
/// need `subscriptions.grant`. Audited.
pub const CODES_CREATE: &str = "codes.create";
/// Disable a redeem code batch or a single code (part of `codes.manage`). Audited.
pub const CODES_DISABLE: &str = "codes.disable";
/// See generated redeem codes again, in full, in the batch panel (ADR 0059): only codes made since
/// they are kept sealed with the server key. Also sees batches. Not part of `codes.manage`; no role
/// gets it by a migration, the owners add it. Audited.
pub const CODES_REVEAL: &str = "codes.reveal";
/// Delete a revoked (disabled) batch of redeem codes for good, with its codes and the list of who
/// used them; what people got stays theirs (ADR 0107). Also sees batches. Not part of
/// `codes.manage`. Audited.
pub const CODES_DELETE: &str = "codes.delete";
/// See shop items as staff, hidden ones included (`shop.manage` still does).
pub const SHOP_ITEMS_VIEW: &str = "shop.items_view";
/// Create and change shop items (part of `shop.manage`). Audited.
pub const SHOP_ITEMS_EDIT: &str = "shop.items_edit";
/// Delete shop items (part of `shop.manage`). Audited.
pub const SHOP_ITEMS_DELETE: &str = "shop.items_delete";
/// Arrange the shop: which item leads it and the order of its shelves (part of `shop.manage`).
/// Audited.
pub const SHOP_ITEMS_ARRANGE: &str = "shop.items_arrange";
/// Delete chat badges and paints (part of `cosmetics.manage`, which keeps creating and changing
/// them). Audited.
pub const COSMETICS_DELETE: &str = "cosmetics.delete";
/// Read the staff notes on an account (`users.notes` still does).
pub const USERS_NOTES_VIEW: &str = "users.notes_view";
/// Add a staff note to an account (part of `users.notes`). Audited.
pub const USERS_NOTES_ADD: &str = "users.notes_add";
/// Delete a staff note (part of `users.notes`). Audited.
pub const USERS_NOTES_DELETE: &str = "users.notes_delete";
/// Write a message to chosen accounts: inbox, banner or pop-up (ADR 0123). Audited.
pub const USERS_MESSAGE: &str = "users.message";
/// See the messages staff sent, to whom they went and who wrote each.
pub const USERS_MESSAGES_VIEW: &str = "users.messages_view";
/// Take a sent message back. Audited.
pub const USERS_MESSAGES_WITHDRAW: &str = "users.messages_withdraw";
/// See events and their event sets (`events.manage` still does).
pub const EVENTS_VIEW: &str = "events.view";
/// Make and change events and edit their event sets (part of `events.manage`). Audited.
pub const EVENTS_EDIT: &str = "events.edit";
/// Delete events (part of `events.manage`). Audited.
pub const EVENTS_DELETE: &str = "events.delete";
/// Set up and change an event's gift goals (part of `events.manage`). Audited.
pub const EVENTS_GIFT_GOALS: &str = "events.gift_goals";
/// See other people's hidden and private sets (part of `sets.edit_any`).
pub const SETS_VIEW_HIDDEN: &str = "sets.view_hidden";
/// Add, remove and rename emotes in any set (part of `sets.edit_any`). Audited.
pub const SETS_EDIT_ENTRIES: &str = "sets.edit_entries";
/// Change any set's visibility (part of `sets.edit_any`). Audited.
pub const SETS_VISIBILITY: &str = "sets.visibility";
/// Change any set's capacity (part of `sets.edit_any`). Audited.
pub const SETS_CAPACITY: &str = "sets.capacity";
/// Change the rate limits of a role (part of `roles.manage`, which keeps creating, editing and
/// deleting roles). Audited.
pub const ROLES_LIMITS: &str = "roles.limits";
/// Run the AVIF backfill (part of `roles.manage`). Audited.
pub const SITE_BACKFILL: &str = "site.backfill";

// Finer permissions, part 2 (ADR 0010, amendment 2026/12/24), in the same pattern: the broad one
// keeps working, a finer write permission passes the read check of its own area, and a migration
// gave each to every role that names the broad one.

/// Create and change chat badges and their pictures (part of `cosmetics.manage`). Audited.
pub const COSMETICS_BADGES: &str = "cosmetics.badges";
/// Create and change paints and their pictures, the paint studio included (part of
/// `cosmetics.manage`). Audited.
pub const COSMETICS_PAINTS: &str = "cosmetics.paints";
/// See campaigns and their rules (`campaigns.manage` still does).
pub const CAMPAIGNS_VIEW: &str = "campaigns.view";
/// Make, change and switch campaigns and rules on and off (part of `campaigns.manage`). Audited.
pub const CAMPAIGNS_EDIT: &str = "campaigns.edit";
/// Remove campaigns and rules (part of `campaigns.manage`). Audited.
pub const CAMPAIGNS_DELETE: &str = "campaigns.delete";
/// Pause the shop and set its banner (part of `shop.manage`, ADR 0076). Audited.
pub const SHOP_STATUS: &str = "shop.status";
/// See the money figures on the statistics page without opening orders (part of `shop.orders`).
/// The page itself needs `stats.view`.
pub const STATS_MONEY: &str = "stats.money";
/// See the API tokens staff made for an account (part of `users.api_tokens`). Never a token.
pub const USERS_API_TOKENS_VIEW: &str = "users.api_tokens_view";
/// Make an API token for an account (part of `users.api_tokens`). Audited.
pub const USERS_API_TOKENS_CREATE: &str = "users.api_tokens_create";
/// Revoke an account's API token (part of `users.api_tokens`). Audited.
pub const USERS_API_TOKENS_REVOKE: &str = "users.api_tokens_revoke";
/// Delete any account's set, default and personal ones included (part of `sets.edit_any`). Audited.
pub const SETS_DELETE: &str = "sets.delete";
/// Make further personal sets, for themselves and for accounts they reach (ADR 0120; part of
/// `sets.edit_any`). Audited.
pub const SETS_PERSONAL: &str = "sets.personal";

// Bug reports (ADR 0062). No role gets them by a migration; the owners add them.

/// See the bug report queue and every report.
pub const BUGS_VIEW: &str = "bugs.view";
/// Assign bug reports and set their status and priority; also sees them (`bugs.view`). Audited.
pub const BUGS_MANAGE: &str = "bugs.manage";

// Seasonal emotes (ADR 0063). A migration gives `seasonal.review` to every role that names
// `emotes.review`, and both to the built-in Admin role.

/// The season list and its dates: add, rename and retire seasons, set each year's dates. Audited.
pub const SEASONS_MANAGE: &str = "seasons.manage";
/// Review seasonal links (approve, reject, change their season or original, keep a reported one)
/// and group emotes into families. Audited.
pub const SEASONAL_REVIEW: &str = "seasonal.review";

// Developer apps (ADR 0100). Part of no other permission, and no role gets them by a migration; the
// owners add them. Changing and revoking also see the apps.

/// See every developer app, its owner, scopes and usage in numbers. Never who uses it.
pub const APPS_VIEW: &str = "apps.view";
/// Give scopes to a developer app and take them away; also sees them (`apps.view`). Audited; the
/// app's owner is told.
pub const APPS_SCOPES: &str = "apps.scopes";
/// Revoke a developer app, ending every sign-in it made, and restore one; also sees them
/// (`apps.view`). Audited; the app's owner is told.
pub const APPS_REVOKE: &str = "apps.revoke";

// Everyday permissions (ADR 0010, amendment 2026/11/22). The built-in User role allows them, so
// every account has them until a more senior role denies them (a "Muted" role, say).

/// Register a developer app (ADR 0083). Apps already registered keep working and stay editable.
pub const APPS_REGISTER: &str = "apps.register";
/// Upload emotes (`POST /v1/emotes`), for yourself or as an account editor.
pub const EMOTES_UPLOAD: &str = "emotes.upload";
/// Remove an account's custom profile picture (ADR 0051): it reverts to the connection's, and
/// the same picture is removed from every account that uploaded it.
pub const AVATARS_REMOVE: &str = "avatars.remove";
/// Stop an account uploading profile pictures, for good or until a time, and lift that.
pub const AVATARS_RESTRICT: &str = "avatars.restrict";
/// Remove an offline screen (ADR 0093): it goes from every account with the same file, which can't
/// be uploaded again until the block is lifted.
pub const OFFLINE_SCREENS_REMOVE: &str = "offline_screens.remove";
/// Stop an account uploading offline screens, for good or until a time, and lift that.
pub const OFFLINE_SCREENS_RESTRICT: &str = "offline_screens.restrict";
/// File reports on emotes.
pub const REPORTS_FILE: &str = "reports.file";

/// Every permission that exists. A role can only hold names from this list.
pub const ALL: &[&str] = &[
    EMOTES_REVIEW,
    EMOTES_TAKEDOWN,
    EMOTES_EDIT_ANY,
    SETS_EDIT_ANY,
    GLOBAL_SET_EDIT,
    USERS_VIEW,
    USERS_RESTRICT,
    ROLES_MANAGE,
    AUDIT_VIEW,
    COSMETICS_MANAGE,
    COSMETICS_GRANT,
    SHOP_MANAGE,
    SHOP_ORDERS,
    CODES_MANAGE,
    ROLES_ASSIGN,
    REPORTS_MANAGE,
    USERS_RESTRICT_UPLOADS,
    USERS_RESTRICT_TICKETS,
    USERS_BLOCK,
    USERS_SESSIONS,
    USERS_API_TOKENS,
    USERS_NOTES,
    ENTITLEMENTS_VIEW,
    BILLING_VIEW,
    SUBSCRIPTIONS_MANAGE,
    EMOTES_DELETE_ANY,
    EDITORS_MANAGE_ANY,
    CHANNELS_MANAGE_ANY,
    REVIEW_SETTINGS,
    PLANNER_VIEW,
    PLANNER_MANAGE,
    SITE_ANNOUNCE,
    EMOTES_FLAGS,
    EMOTES_UPLOAD,
    REPORTS_FILE,
    EMOTES_REVIEW_PERSONAL,
    EMOTES_TRANSFER,
    EMOTES_MERGE,
    EMOTES_VIEW_DELETED,
    EMOTES_RESTORE,
    UPLOADS_GRANT_INSTANT,
    EVENTS_MANAGE,
    EVENTS_GRANT,
    EVENTS_EDIT_HELD,
    EVENTS_REVOKE,
    GLOBAL_SET_SWITCH,
    ACCOUNTS_VIEW_PRIVATE,
    COSMETICS_GRANT_ALL,
    COSMETICS_SUBSCRIBER_REWARDS,
    COSMETICS_SUBSCRIBER_RUN,
    USERS_RESTRICTION_HISTORY,
    USERS_KARMA,
    USERS_KARMA_RESET,
    STANDING_SETTINGS,
    SLOTS_VIEW,
    SLOTS_MANAGE,
    NAMES_SETTINGS,
    AVATARS_REMOVE,
    AVATARS_RESTRICT,
    OFFLINE_SCREENS_REMOVE,
    OFFLINE_SCREENS_RESTRICT,
    SHOP_REFUND,
    SUBSCRIPTIONS_REFUND,
    SUBSCRIPTIONS_GRANT,
    CAMPAIGNS_MANAGE,
    CODES_VIEW,
    CODES_CREATE,
    CODES_DISABLE,
    CODES_REVEAL,
    CODES_DELETE,
    SHOP_ITEMS_VIEW,
    SHOP_ITEMS_EDIT,
    SHOP_ITEMS_DELETE,
    SHOP_ITEMS_ARRANGE,
    COSMETICS_DELETE,
    USERS_NOTES_VIEW,
    USERS_NOTES_ADD,
    USERS_NOTES_DELETE,
    USERS_MESSAGE,
    USERS_MESSAGES_VIEW,
    USERS_MESSAGES_WITHDRAW,
    EVENTS_VIEW,
    EVENTS_EDIT,
    EVENTS_DELETE,
    EVENTS_GIFT_GOALS,
    SETS_VIEW_HIDDEN,
    SETS_EDIT_ENTRIES,
    SETS_VISIBILITY,
    SETS_CAPACITY,
    ROLES_LIMITS,
    SITE_BACKFILL,
    USERS_RESTRICT_BUG_REPORTS,
    BUGS_VIEW,
    BUGS_MANAGE,
    SEASONS_MANAGE,
    SEASONAL_REVIEW,
    STATS_VIEW,
    COSMETICS_BADGES,
    COSMETICS_PAINTS,
    CAMPAIGNS_VIEW,
    CAMPAIGNS_EDIT,
    CAMPAIGNS_DELETE,
    SHOP_STATUS,
    STATS_MONEY,
    USERS_API_TOKENS_VIEW,
    USERS_API_TOKENS_CREATE,
    USERS_API_TOKENS_REVOKE,
    SETS_DELETE,
    SETS_PERSONAL,
    APPS_REGISTER,
    USERS_LINKED_ACCOUNTS,
    USERS_RESTRICT_IPS,
    APPS_VIEW,
    APPS_SCOPES,
    APPS_REVOKE,
    EMOTES_BLOCKS_VIEW,
    EMOTES_BLOCKS_LIFT,
];

/// What anyone with `roles.manage` may add to the built-in User role, which every account holds
/// (ADR 0010, amendment 2026/11/20): permissions that are fine for everyone. Every other
/// permission is a staff one, which only the owners add to that role.
pub const USER_ROLE_ALLOWED: &[&str] = &[EMOTES_UPLOAD, REPORTS_FILE, APPS_REGISTER];

pub fn is_known(name: &str) -> bool {
    ALL.contains(&name)
}

/// What a role says about one permission. A role that names neither leaves it to the roles below
/// (inherit), which is the same as having no row for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Effect {
    Allow,
    Deny,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

/// The role that decided a permission, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision<R> {
    pub effect: Effect,
    pub role: R,
    pub position: i32,
}

/// The one rule for what an account may do (ADR 0010, amendment 2026/11/22). `grants` are the
/// explicit Allow and Deny rows of every role the account holds, the built-in User role
/// (position 0) included, as `(role, position, permission, effect)`. For each permission the
/// most senior role that names it decides; at equal positions Deny wins. A permission no role
/// names is not granted. The owners are not resolved here: they hold everything.
pub fn resolve<R: Copy>(
    grants: impl IntoIterator<Item = (R, i32, String, Effect)>,
) -> std::collections::BTreeMap<String, Decision<R>> {
    let mut out: std::collections::BTreeMap<String, Decision<R>> = Default::default();
    for (role, position, permission, effect) in grants {
        let new = Decision {
            effect,
            role,
            position,
        };
        match out.get(&permission) {
            Some(old)
                if (old.position, old.effect == Effect::Deny)
                    >= (position, effect == Effect::Deny) => {}
            _ => {
                out.insert(permission, new);
            }
        }
    }
    out
}

/// The permissions `resolve` granted, sorted.
pub fn granted<R>(decisions: &std::collections::BTreeMap<String, Decision<R>>) -> Vec<String> {
    decisions
        .iter()
        .filter(|(_, d)| d.effect == Effect::Allow)
        .map(|(p, _)| p.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn names_are_unique_and_namespaced() {
        let unique: HashSet<_> = ALL.iter().collect();
        assert_eq!(unique.len(), ALL.len());
        for name in ALL {
            let (area, action) = name.split_once('.').unwrap();
            assert!(!area.is_empty() && !action.is_empty(), "{name}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
                "{name}"
            );
        }
    }

    fn row(role: u8, position: i32, perm: &str, effect: Effect) -> (u8, i32, String, Effect) {
        (role, position, perm.to_owned(), effect)
    }

    #[test]
    fn a_deny_above_an_allow_wins() {
        // "Muted" (5) denies uploading, which the User role (0) allows.
        let d = resolve([
            row(0, 0, EMOTES_UPLOAD, Effect::Allow),
            row(5, 5, EMOTES_UPLOAD, Effect::Deny),
        ]);
        assert_eq!(d[EMOTES_UPLOAD].effect, Effect::Deny);
        assert_eq!(d[EMOTES_UPLOAD].role, 5);
        assert!(granted(&d).is_empty());
        // The order rows come in changes nothing.
        let d = resolve([
            row(5, 5, EMOTES_UPLOAD, Effect::Deny),
            row(0, 0, EMOTES_UPLOAD, Effect::Allow),
        ]);
        assert_eq!(d[EMOTES_UPLOAD].effect, Effect::Deny);
    }

    #[test]
    fn an_allow_above_a_deny_wins() {
        let d = resolve([
            row(5, 5, EMOTES_UPLOAD, Effect::Deny),
            row(9, 50, EMOTES_UPLOAD, Effect::Allow),
            row(0, 0, EMOTES_UPLOAD, Effect::Allow),
        ]);
        assert_eq!(d[EMOTES_UPLOAD].effect, Effect::Allow);
        assert_eq!(d[EMOTES_UPLOAD].role, 9);
        assert_eq!(granted(&d), [EMOTES_UPLOAD]);
    }

    #[test]
    fn inherit_falls_through_and_nothing_is_not_granted() {
        // Role 5 says nothing about uploading: the User role's Allow decides.
        let d = resolve([
            row(5, 5, EMOTES_REVIEW, Effect::Allow),
            row(0, 0, EMOTES_UPLOAD, Effect::Allow),
        ]);
        assert_eq!(d[EMOTES_UPLOAD].role, 0);
        assert_eq!(granted(&d), [EMOTES_REVIEW, EMOTES_UPLOAD]);
        assert!(!d.contains_key(AUDIT_VIEW));
        assert!(resolve(Vec::<(u8, i32, String, Effect)>::new()).is_empty());
    }

    #[test]
    fn at_equal_positions_deny_wins() {
        for rows in [
            [
                row(1, 7, AUDIT_VIEW, Effect::Allow),
                row(2, 7, AUDIT_VIEW, Effect::Deny),
            ],
            [
                row(2, 7, AUDIT_VIEW, Effect::Deny),
                row(1, 7, AUDIT_VIEW, Effect::Allow),
            ],
        ] {
            let d = resolve(rows);
            assert_eq!(d[AUDIT_VIEW].effect, Effect::Deny);
            assert_eq!(d[AUDIT_VIEW].role, 2);
        }
    }

    #[test]
    fn effects_round_trip_and_everyday_permissions_are_known() {
        for e in [Effect::Allow, Effect::Deny] {
            assert_eq!(Effect::parse(e.as_str()), Some(e));
        }
        assert_eq!(Effect::parse("inherit"), None);
        for p in USER_ROLE_ALLOWED {
            assert!(is_known(p));
        }
    }

    #[test]
    fn unknown_names_are_rejected() {
        assert!(is_known("emotes.review"));
        assert!(!is_known("emotes.everything"));
        assert!(!is_known(""));
    }
}
