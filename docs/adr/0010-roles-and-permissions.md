# 0010: Roles and permissions

- Status: accepted
- Date: 2026/11/16

## Context
A moderation team exists from day one. Admins must create roles, choose a role's permissions and assign roles, and every change must be traceable. Fixed roles (user, moderator, admin) are not enough.

## Decision
- Tables:
  - `roles` (id, name, description, position, created_by, created_at)
  - `role_permissions` (role_id, permission)
  - `account_roles` (account_id, role_id, granted_by, granted_at)
- An account's permissions are the union of its roles' permissions.
- Permission names are constants in `crates/shared`, never free text:
  - `emotes.review`
  - `emotes.takedown`
  - `emotes.edit_any`
  - `sets.edit_any`
  - `global_set.edit`
  - `users.view`
  - `users.restrict`
  - `roles.manage`
  - `audit.view`

  Later phases add their own (`cosmetics.*`).
- Rules:
  - **Owner:** the account IDs in `CYEX_TV_OWNER_IDS` have every permission and can't be demoted through the API.
  - **No escalation:** you can only grant permissions you hold, and only edit or assign roles below your highest `position`.
  - **No lock-out:** the last holder of `roles.manage` (besides the owner) can't remove it from themselves.
- Every change to roles, permissions or assignments writes `audit_log` with before and after.
- Permission checks happen in one extractor in `crates/auth`. Each handler names the permission it needs, so a missing check is visible in review.

## Consequences
- Flexible enough for a growing team.
- Needs good admin pages (Phase 6) and full tests of the escalation rules (Phase 2).

## Amendment 2026/11/19: built-in roles, finer permissions, timed restrictions

Owner feedback (section F): a default "User" role that starts empty and can be edited, an "Admin" role, and an invisible role above every admin; nobody edits the role they hold; more and finer permissions with readable names, grouped; bans from uploading and from filing tickets, for a time or for good.

### Built-in roles
`roles.system` marks three roles (migration `default_roles`):

| Role | Position | Rules |
|---|---|---|
| Owner (`root`) | 1 000 000, the column's maximum | Held by the accounts in `CYEX_TV_OWNER_IDS` only, without an assignment row. Holds every permission in code (no permission rows), so permissions added later are included. Listed only to its holders; to anyone else it is `not_found`, even by ID. Never granted, edited or deleted through the API (`built_in_role`). |
| Admin (`admin`) | 1000 | Seeded with every permission that existed on 2026/11/19. Assigned like any role; can't be deleted. |
| User (`user`) | 0 | Every account holds it without an assignment, so its permissions are everyone's (`roles::permissions_of` adds them). Starts empty. Its name, description and permissions can change; it is never assigned or taken away, and stays at position 0. |

Custom roles sit between them: positions 1 to 999 999 (`bad_position` otherwise).

### New rules
- **Not your own role** (until ADR 0116): nobody edits or deletes a role they hold through an assignment, the owner included (`own_role`). Assigning already required a role strictly below your highest, so you can't give away a role at or above your own. The User role is exempt (everyone holds it); only those whose highest role is above 0 can edit it, with the usual no-escalation rule for what it grants.
- The lock-out rule stays; deleting or emptying your own manager role is now refused earlier by "not your own role".
- A role that an event which isn't over is claimed with can't be deleted (`role_in_use`): without it the event would be open to everyone.
- `roles` and `accountRoles` return `builtIn`, and for the caller `editable` and `assignable`, so pages follow the rules without repeating them.

### Finer permissions
Each narrows part of an older, broader permission; the broad one keeps working, so nothing that worked stops working.

| Permission | What it allows | Broader one that also allows it |
|---|---|---|
| `roles.assign` | give and take roles below yours (without editing roles) | `roles.manage` |
| `reports.manage` | the report queue, dismissing and acting on reports | `emotes.review`, `emotes.takedown` |
| `users.restrict_uploads` | stop uploads | `users.restrict` |
| `users.restrict_tickets` | stop reports and tickets | `users.restrict` |
| `users.block` | block the account (no sign-in, sessions end) | `users.restrict` |
| `users.sessions` | see an account's sessions | |
| `users.api_tokens` | make, see and revoke long-lasting API tokens for an account (0091); never shows a token | |
| `users.notes` | read and write staff notes | |
| `entitlements.view` | the entitlement graph | `cosmetics.grant` |
| `billing.view` | an account's orders and payments | `shop.orders` |
| `subscriptions.manage` | subscriptions (none exist yet) | |

The website names and groups them for people (Emotes, Sets, Users, Moderation, Tickets and reports, Cosmetics, Shop and billing, Roles, System) in `apps/web/src/lib/admin/permissions.ts`; a test there fails when a permission here has no label.

### Timed restrictions
An account has three holds: uploads (`restricted_at`), tickets (`tickets_blocked_at`, new: no reports) and the whole account (`blocked_at`). Each has an end (`*_until`, NULL for good; migration `timed_restrictions`). Every read treats a hold whose end has passed as absent, in Rust (`accounts::get` and every query using its column list) and in SQL (`blocked_until <= now()` beside each `blocked_at IS NULL`), so nothing has to sweep. Holds left behind by an identity (`identity_holds`) carry their end and the tickets hold; merging two keeps the longer one.

`placeRestriction(accountId, { kind, until, reason })` and `liftRestriction(accountId, kind, reason)` need `users.restrict` or the kind's own permission; the target must be below the caller's highest role, and the owner can't be restricted. A reason (1 to 500 characters) is required; ends are in the future and at most ten years out. Every one placed or lifted is a row in `account_restrictions` (who, why, until, lifted by) and an audit row (`account.restriction_placed`, `account.restriction_lifted`). The older `restrictAccount` switch still works, for good and without a reason, and is recorded there too.

### Amendment 2026/11/19, part 2: the staff account dashboard and the entitlement graph
- **Staff notes** (migration `staff_notes`): `staffNotes`, `addStaffNote`, `deleteStaffNote`, all `users.notes`. Notes have an author and a time; only the author (or the owner) deletes one, and a deleted note keeps its row. Audited (`account.note_added`, `account.note_deleted`).
- **Sessions:** `accountSessions(accountId)` with `users.sessions`, the same shape as `mySessions`; never tokens.
- **Billing:** `orders(accountId)` also takes `billing.view` when narrowed to one account; every order and refunds still need `shop.orders`. `accountSubscriptions(accountId)` (`billing.view`, `subscriptions.manage` or `shop.orders`) returns past, current and future subscriptions; none exist yet, so it is empty until they do. The shape (`plan`, `state`, `startsAt`, `endsAt`, `source`) is fixed now so pages can be built against it.
- **Entitlement graph:** `entitlementGraph(accountId)` and `entitlementHolders(kind, id)` (`entitlements.view` or `cosmetics.grant`) return grants: what (badge, paint, role), where it came from (`STAFF`, `PURCHASE` with the order, `CODE` with the batch, `EVENT`, `DEFAULT` for the User role, `OWNER` for the top role), who gave it, when, and when and by whom it was taken away. Built from the entitlement tables, `shop_order_entitlements` of refunded orders, code redemptions, `account_roles` and the audit log (`cosmetic.granted`, `cosmetic.revoked`, `role.assigned`, `role.unassigned`, `role.deleted`). The top role shows only to the owners. A grant made before the audit log knew of it has no time.

### Amendment 2026/11/19, part 3: acting on anyone's emotes and editors
The owner asked for role permissions to edit anyone's emotes and editors. `emotes.edit_any` already renamed, retagged and changed the flags and visibility of anyone's emote, so it stays as it is; two permissions are new, so no role gains anything it didn't have (the built-in Admin role, which starts with every permission, gets both; migration `global_emote_editor_perms`):

| Permission | What it allows | Audited as |
|---|---|---|
| `emotes.delete_any` | delete anyone's emote, as its owner can (it leaves every set) | `emote.deleted`, with the emote as it was and `"via": "emotes.delete_any"` |
| `editors.manage_any` | list, add, change and remove any account's editors on its behalf, with every flag but the billing ones: those open the customer's payment portal, so only the account's owner gives them | `account.editor_added`, `_updated`, `_removed` on the owner's account, with `"via": "editors.manage_any"` |

`accountEmotes(accountId)` also takes `emotes.edit_any` and `emotes.delete_any`, so holders can find what to act on. The admin account page shows an Editors panel with `editors.manage_any`, and the emote page shows its edit form and delete button to holders of the matching permission.

### Amendment 2026/11/20: security review fixes
- **`editors.manage_any` respects the owner and seniority.** Staff manage another account's editors only when that account is not one of the owners (`CYEX_TV_OWNER_IDS`; `owner_protected`) and its most senior role is below the staff member's own highest role (`not_below_you`, the same rule as restricting). This covers reading the list too. Below that, staff keep what part 3 gave them: every flag but billing, every set, audited with `"via": "editors.manage_any"`. Before this, an Admin could make themselves an editor of the owner's account with every flag.
- **The User role and staff permissions.** Every account holds the User role, so a staff permission there is everyone's. Adding a permission to it needs the owner unless the permission is on `permissions::USER_ROLE_ALLOWED` (permissions fine for everyone; empty today, since every permission is a staff one): `owner_only` otherwise. Renaming it and taking permissions away stay open to anyone who may edit it.
- **Not your own holds.** Nobody places, changes or lifts a restriction on their own account (`own_account`), whatever they hold: lifting one would undo what someone more senior decided.

## Amendment 2026/11/22: Deny, and invisible roles

Owner request: a role can switch a permission on or off on its own, so a role placed above the default User role can block something everyone else may do (and beats any lower role that allows it); and a role can be invisible, so it doesn't show up or throw off orderings by role.

### Allow, Deny, Inherit
- `role_permissions.effect` is `allow` or `deny` (migration `role_deny_invisible`); no row is Inherit. Every row before it was a grant, so all of them are `allow` and nobody gains or loses anything.
- **The rule** (`permissions::resolve`, used by `roles::permissions_of`, which every permission check in the api goes through via `catalog::permissions_of`): walk the account's roles from the highest position down, the built-in User role (position 0) last; the first role that allows or denies the permission decides; at equal positions Deny wins; if no role names it, it is not granted. The owners (`CYEX_TV_OWNER_IDS`) are not resolved: they hold every permission and can't be denied. An app session (ADR 0021) still holds only what the User role allows.
- `holders_of` (the lock-out rule's managers) follows the same rule, so a Deny of `roles.manage` above someone's Admin role takes them out of the count.
- **No escalation, either way:** changing what a role says about a permission (Allow, Deny or back to Inherit) needs you to hold it, unless you are an owner. Deleting a role takes away what it denies, and moving it can change all it allows and denies, so they need you to hold those. Assigning a role still needs you to hold what it allows. The User role's owner-only rule is unchanged for Allows; a Deny there changes nothing (it is last) and the editor doesn't offer it.
- GraphQL, additive: `Role.denies`, `CreateRoleInput.denies`, `UpdateRoleInput.denies` (a list given replaces its own effect and takes its names out of the other list; a name in both is `bad_permissions`). `Role.permissions` keeps meaning what the role allows. `accountPermissions(accountId)` (own, or `roles.manage`/`roles.assign`/`users.view`) gives, per permission, whether it is granted and which role decided it (`owner: true` for an owner; the top role is named to the owners only). Audit snapshots of `role.created`/`role.updated` carry `denies` and `invisible`.
- **Everyday permissions:** `emotes.upload` (checked by `POST /v1/emotes`) and `reports.file` (`reportEmote`) are new and allowed by the User role, and are on `USER_ROLE_ALLOWED`. A "Muted" role above User that denies one stops it for its holders only. The website doesn't count them as admin permissions.
- There is no permission cache: permissions are read from the database on each request, so a change applies at once. The per-account limits cache is dropped on every role edit as well as on assignment changes.

### Invisible roles
- `roles.invisible` (migration `role_deny_invisible`), separate from `public`. An invisible role is never shown publicly (`accountProfile.roles`, so profiles and user cards), even when `public` is on; its holders on the website (`me.roles`, with `invisible`; an app they signed in to isn't told) and staff (`roles`, `accountRoles`) still see it. The owners' top role is invisible.
- Ordering: any public ordering by role must use `roles::display_rank`, which skips invisible and non-public roles. Today no public list orders by role at all: the emote page's channels (`emoteChannels`) are ordered by when the emote was added to the channel's active set (newest first, then channel id), and the other channel and editor lists by time or id. Seniority checks (`may_act_on`, "below your highest role") are authorisation, not display, and still count invisible roles.

## Amendment 2026/11/30: staff abilities are permissions of their own

Owner rule: every ability described as "admins and users with the proper perms" is its own permission, switched on or off per role in the role editor; not a hard-coded staff or owner check, and not a ride on a broader permission. An audit of the features merged 2026/11/29-30 found four that rode on broader permissions. Each now has its own (`permissions.rs`, labels in `apps/web/src/lib/admin/permissions.ts`), checked by the API and followed by the website. Migration `staff_permissions` gives each to every role that had the ability before, with the same Allow or Deny, so nobody gains or loses anything.

| Ability | Was | Now | Migration gives it to roles holding |
|---|---|---|---|
| Someone else's profile Overview and Editors tabs (read-only; `accountEditors(accountId)` with each editor's permissions) | `users.view` (website only; the API refused the list) | `accounts.view_private` | `users.view` |
| Set the "all cosmetics" flag (`setAllCosmetics`) | `cosmetics.grant` | `cosmetics.grant_all` (reading the flag also takes `cosmetics.grant` or `entitlements.view`, as before) | `cosmetics.grant` |
| An account's restriction history (`accountRestrictions`) | `users.view` or any restrict permission | `users.restriction_history` | `users.view`, `users.restrict`, `users.restrict_uploads`, `users.restrict_tickets`, `users.block` |
| Someone else's upload standing and its history beyond the public view (ADR 0041 amendment 2 made `accountKarma` and `accountKarmaHistory` public: what stays staff-only is the names of private emotes in the history and the "Instant approval" flag, `accountInstantApproval`, which `uploads.grant_instant` also reads) | `users.view`, `users.restrict`, `users.restrict_uploads` | `users.karma` | those three |
| Reset it (`resetAccountKarma`) | `users.restrict`, `users.restrict_uploads` | `users.karma_reset` | those two |

`accounts.view_private` reaches the same accounts as `editors.manage_any`: never the owners' (`owner_protected`) and only below your highest role (`not_below_you`). Where it is refused, the website shows the public names instead.

Already compliant, unchanged: managing another account's editors and the editor permissions dialog (`editors.manage_any`), staff notes (`users.notes`; deleting someone else's note stays the author's or the owners', as decided in part 2), the admin account Overview (each tile follows its own permission), and the emote import (no staff-only part). The profile Activity feed's full history for staff (2026/11/22) still follows `users.view`; it was not part of this audit.

## Amendment 2027/01/12: refunds are permissions of their own

Owner rule: every payment-related staff ability is adjustable one by one in the role editor. Refunding moved off the permissions that read orders and billing. Migration `refund_permissions` gives both new permissions to every role that names `shop.orders`, with the same Allow or Deny, so nobody gains or loses anything.

| Permission | Allows |
|---|---|
| `shop.orders` | See every order (the orders page, `orders`, `orderTopBuyers`), and an account's subscription periods, renewal state and subscription payments. No longer refunds. |
| `shop.refund` (new) | Refund a one-time order (`refundOrder`). Finding it needs `shop.orders` (or `billing.view` on the account page). |
| `billing.view` | See one account's orders, subscription periods, renewal state and subscription payments. Never refunds. |
| `subscriptions.manage` | Reads the same subscription data as `billing.view`; changes nothing today. |
| `subscriptions.grant` (new, 2026/12/04, ADR 0055) | Give subscription time without Polar's checkout: days straight to an account (`grantSubscription`) and code batches with `skipCheckout`. No role gets it by a migration; the owners add it. |
| `subscriptions.refund` (new) | Refund a subscription payment (`refundSubscriptionPayment`, ADR 0049). Finding it needs `billing.view`, `subscriptions.manage` or `shop.orders`: a refund permission alone reads nothing. |

## Amendment 2026/12/04: seven broad staff permissions get finer ones

Owner rule, as before: staff abilities are adjustable one by one in the role editor. Seven permissions that bundled several abilities each get finer ones, in the pattern of the 2026/11/19 amendment: the broad permission keeps working and still allows everything it allowed, and each call site accepts the broad one or the matching finer one. A finer write permission also passes the read check of its own area (someone who may create code batches sees them). No behaviour, error code or API shape changes. Migration `finer_permissions` gives each finer permission to every role that names its broad one, with the same Allow or Deny, so nobody gains or loses anything. Running it again adds nothing.

| Permission | Allows |
|---|---|
| `codes.manage` | Everything about redeem codes, as before. |
| `codes.view` (new) | See batches, their codes and who redeemed them. |
| `codes.create` (new) | Make a batch (also sees batches). Codes that skip the checkout still need `subscriptions.grant`. |
| `codes.disable` (new) | Disable and enable a batch or a single code (also sees batches). |
| `codes.reveal` (new, 2026/12/07, ADR 0059) | See generated codes again in full (`revealRedeemCodes`, audited), only those kept sealed with the server key; also sees batches. Not part of `codes.manage`; no role gets it by a migration, the owners add it. |
| `codes.delete` (new, 2026/12/28, ADR 0107) | Delete a disabled batch for good, with its codes and redemption list (audited); also sees batches. Not part of `codes.manage`; the built-in Admin role gets it, the owners add it to others. |
| `shop.manage` | Everything about shop items, as before. |
| `shop.items_view` (new) | See every shop item as staff, deleted and hidden ones included. |
| `shop.items_edit` (new) | Create and change shop items (also sees them). |
| `shop.items_delete` (new) | Delete shop items (also sees them). |
| `shop.items_arrange` (new, 2027/01/01, ADR 0118) | Arrange the shop: the item that leads it and the order of its shelves (also sees items). Part of `shop.manage`; no role gets it by a migration. |
| `cosmetics.manage` | Create and change badges and paints and their images; still deletes them too. |
| `cosmetics.delete` (new) | Delete badges and paints. |
| `users.notes` | Read, add and delete staff notes, as before (deleting someone else's note stays the author's or the owners'). |
| `users.notes_view` (new) | Read the notes on an account. |
| `users.notes_add` (new) | Add a note (also reads them). |
| `users.notes_delete` (new) | Delete a note, under the same author rule (also reads them). |
| `events.manage` | Everything about events, as before. `events.edit_held` stays a separate permission needed on top to change an event set people hold. |
| `events.view` (new) | See events, drafts included, and their orders. |
| `events.edit` (new) | Make and change events, and edit their event sets (also sees events). |
| `events.delete` (new) | Delete events (also sees events). |
| `events.gift_goals` (new) | See and change an event's gift goals. |
| `sets.edit_any` | Everything staff do to anyone's sets, as before. |
| `sets.view_hidden` (new) | See other people's unlisted and private sets, and the sets of an account pending deletion. |
| `sets.edit_entries` (new) | Add, remove and rename emotes in any set, and rename it. Never deletes a set, changes its capacity or its visibility. |
| `sets.visibility` (new) | List, unlist or hide any set, and make a set unlisted or private. |
| `sets.capacity` (new) | Override any set's capacity, personal sets' slots included. |
| `roles.manage` | Create, edit and delete roles, as before; still allows the two below. |
| `roles.limits` (new) | See the default API limits and a role's limits, and change them (`role.limits_changed`). |
| `site.backfill` (new) | Start the AVIF backfill. |

The three set permissions that change something (`sets.edit_entries`, `sets.visibility`, `sets.capacity`) each also pass the check for seeing hidden sets, so the set is found. A request that changes several things at once (`updateSet` with a name and a capacity) needs the finer permission for each, or `sets.edit_any`. Event sets still need `events.manage` or `events.edit` to be edited, as they needed `events.manage` before.

Left on the broad permission: deleting a set, its editors list and the other `sets.edit_any` checks that are not about entries, visibility, capacity or seeing sets; `roles.manage` for roles themselves and for finding accounts by login (`review.rs`).

## Amendment 2026/12/24: finer permissions for what came since

Owner rule, as before. The features added since the last amendment get finer permissions in the same pattern: the broad one keeps working, a finer write permission also passes its area's read check, and migration `finer_permissions_2` gives each finer one to every role that names its broad one, with the same Allow or Deny.

| Permission | Allows | Given to roles that name |
|---|---|---|
| `cosmetics.badges` (new) | Create and change badges, and upload their pictures. No paints, no deleting. | `cosmetics.manage` |
| `cosmetics.paints` (new) | The paint studio: create and change paints, and upload their pictures. No badges, no deleting. | `cosmetics.manage` |
| `campaigns.view` (new) | See campaigns and their triggers. | `campaigns.manage` |
| `campaigns.edit` (new) | Make and change campaigns and triggers, and switch them on and off (also sees them). | `campaigns.manage` |
| `campaigns.delete` (new) | Delete campaigns and triggers (also sees them). | `campaigns.manage` |
| `shop.status` (new) | Pause the shop and set its banner (ADR 0076). | `shop.manage` |
| `stats.money` (new) | Money on the statistics page without opening orders. `stats.view` is still needed. | `shop.orders` |
| `users.api_tokens_view` (new) | See the API tokens staff made for an account (ADR 0091). | `users.api_tokens` |
| `users.api_tokens_create` (new) | Make one (also sees them). | `users.api_tokens` |
| `users.api_tokens_revoke` (new) | Revoke one (also sees them). | `users.api_tokens` |
| `sets.delete` (new) | Delete any set, default and personal ones included (also sees hidden sets). This was left on `sets.edit_any` before. | `sets.edit_any` |
| `sets.personal` (2027/01/01) | Make extra personal sets, for themselves and accounts they reach (ADR 0120). | `sets.edit_any` |
| `apps.register` (new) | Register developer apps (ADR 0083). Everyone has it through the User role; a Deny on a higher role takes it away. Apps already registered keep working. | the built-in User role |

## Amendment (2026/12/25): nobody gives themselves a role

Owner rule: staff may approve their own emotes and other submissions, but never give themselves a role or change the permissions of a role they hold. The second half was already so (`own_role`) and was lifted by ADR 0116. `assignRole` on your own account now answers `own_account` (403) for everyone but the owner; until now a role below your highest was allowed, which added no permission but could raise a limit (ADR 0031).

## Amendment 2026/12/28: the emote block list, and whose emotes and standing staff may change

| Permission | Allows |
|---|---|
| `emotes.blocks_view` (new) | See the picture files a takedown blocked from being uploaded as an emote (`blockedEmoteFiles`). |
| `emotes.blocks_lift` (new) | Take one off that list, so it can be uploaded again (`liftEmoteFileBlock`, audited `emote.block_lifted`). |

Split by view and lift, as ADR 0100 asks. The migration gives both to the built-in Admin role; no other role gets them.

Moving an emote to another account (`transferEmote`), resetting a standing (`resetAccountKarma`) and turning instant approval on or off (`setInstantApproval`) follow the rule for staff acting on an account: never one of the owners' (`owner_protected`), and only one below your highest role (`not_below_you`). Giving your own emote away stays allowed to holders of `emotes.transfer`.

The same rule covers what an account has: its sets (`sets.edit_any`, `sets.edit_entries`, `sets.visibility`, `sets.capacity`, `sets.delete`) and its emotes (`emotes.edit_any`, `emotes.flags`, `emotes.delete_any`). Staff who are also the account's editors, or an editor of the set, still change what that place covers.

## Amendment 2026/12/29: taking a role away, and the notice about uploads

- `unassignRole` for a role that denies something needs you to hold what it denies (`escalation`), as deleting or moving that role does. The other rules stay.
- An account whose emote uploads staff stop (`placeRestriction` with `UPLOADS`, `restrictAccount`) gets `account.uploads_stopped` in its inbox, with the end and the reason, as for profile pictures and offline screens. Lifting sends nothing, as there. Someone who can't file reports or bug reports is told when they try.

## Amendment 2026/12/29: nobody refunds themselves
The owner decided that staff can't refund what they bought: an order, one item of it, a subscription payment or a gift (`own_account`, before anything is asked of the payment provider). Someone else with the permission does it. The owner may, as with roles and cosmetics. Refunds the system makes by itself (a sold out item) are untouched.
