# 0116: Editing the roles you hold, and the owner's lock

- Status: proposed
- Date: 2027/01/01
- Amends: 0010 ("not your own role", and the amendment of 2026/12/25)

## Context

Nobody could edit a role they hold, the owner included. Once the owner held the Subscriber role, no one was left to edit it. The owner: roles you hold should be editable by staff with the permission to manage roles, and the owner should be able to lock a role against everyone else, admins included.

## Decision

**Staff edit the roles they hold**, their highest one too: name, description, colour, visibility, permissions and limits, with `roles.manage` (limits also with `roles.limits`). `own_role` is no longer answered. What kept people from raising themselves stays:

- They change only permissions they hold, in either direction, so a Deny put on them stays.
- **Their highest role is never moved or deleted by them** (`not_below_you`). Several people share a role like Admin. Someone who also holds a second role could otherwise lower Admin, rank above the others by the second one and act on their accounts.
- A role at their height that they don't hold stays out of reach.
- Nobody but the owner gives themselves a role, and the last holder of `roles.manage` can't remove it.

**The owner edits every role** but the top one.

**The owner can lock a role** (`setRoleLocked`, `roles.locked`). Then only the owner changes its fields, permissions, limits and position, or deletes it. Everyone else gets `role_locked`, whatever they hold. Locking and unlocking are the owner's alone (`owner_only`), so they have no permission of their own: one could be given away. Both are in the audit log (`role.locked`, `role.unlocked`). They take the same database lock as every change of a role, so an edit at the same moment either ends first or is refused.

A lock doesn't stop staff from giving the role to people or taking it away. That was never editing, and it has its own rules.

`Role` says what the page needs: `locked`, `editable`, `movable` (also move and delete) and `lockable`.

## Consequences

- No role is locked to begin with. Admins can now change the Admin role itself, which affects every admin. Lock it where that isn't wanted.
- Someone who may edit roles can raise the limits of a role they hold, and with them their own, up to the most each limit allows. It is in the audit log.
