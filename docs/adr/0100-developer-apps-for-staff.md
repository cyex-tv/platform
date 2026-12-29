# 0100: Developer apps for staff

- Status: accepted (the owner's request, 2026/12/26)
- Date: 2026/12/26
- Amends: 0083 (developer apps), 0010 (permissions)

## Context
Anyone may register an app that people sign in to with cyex.tv (ADR 0083). Staff could only stop one by blocking its owner, and saw neither the apps nor what they do. The owner wants one admin page with every app, its usage, a way to revoke it with an optional reason, and a way to change its scopes. He also wants every admin addition, now and later, to have permissions of its own.

Staff-made API tokens (ADR 0091) are a different thing and stay on the user's admin page.

## Decision

### Permissions
| Permission | Allows |
|---|---|
| `apps.view` | See every app and its usage in numbers |
| `apps.scopes` | Change an app's scopes |
| `apps.revoke` | Revoke an app and restore it |

- The last two also see the apps. None is part of another permission, and no role gets them by a migration; the owners have everything already.
- Staff can't act on their own app, nor on one of an owner or of someone at or above their own highest role. The owners may act on any.
- **From now on every new admin page or staff action gets its own permission, split by view, change and revoke or delete.** AGENTS.md says so, and a test on the admin navigation fails when a page names no permission or shares one with another page. The pages that shared one before are listed there with the reason; the list isn't meant to grow.

### Revoking
In one transaction: the app is marked revoked, its sessions (with their refresh tokens), codes and device grants are deleted, the audit entry is written and its owner is told. The reason is optional; the owner sees it if there is one.

- An app is read from the database on every request, and a revoked one isn't found. So it stops with the next request, even for a sign-in that was finishing at that moment.
- The row stays. The owner sees the app as revoked and can't change or delete it, or register another app while one is revoked.
- Deleting the account keeps a revoked or limited app until the account is erased, so undoing the deletion doesn't bring back a clean slate.
- Restoring deletes whatever sessions are left once more and lets people sign in again. Ended sessions stay ended.

### Scopes
- Staff pick from the known scopes, at least one. To stop an app, revoke it.
- **Taken off**: gone from the app and from every session, code and device grant, at once. The scope goes on the app's `blocked_scopes`: its owner can't add it back to it, nor to another of their apps that doesn't have it, and can't delete the app.
- **Added**: only on the app. A session keeps what its person agreed to, so the scope counts from their next sign-in, which asks. This also holds for a scope that was taken off and given back.

### Usage
- `developer_app_usage` holds counts per app and UTC day: requests, sign-ins, calls refused for a missing scope, and calls each scope allowed. They are added up in memory and written every minute and at exit, so no request writes a row. A crash loses up to a minute.
- They are kept for 90 days. Counting starts with this change (`counted_from`), and the page doesn't show days before that.
- How many people and sessions are signed in, and how many people allowed each scope, is counted from the sessions there are. Only numbers are shown, never who.
- cyex deck is built in and has no row, so it isn't listed or counted.

## Alternatives
- **Delete the app instead of marking it.** Its owner could register it again a minute later, and nobody could restore it.
- **One `apps.manage` permission.** Looking, limiting and ending an app are different risks.
- **Reuse `apps.register` or `users.api_tokens`.** Those are about something else, and giving one would silently give the other.
- **A row per request, or a counter updated per request.** A database write on the busiest path for a statistic.

## Consequences
- Someone can still start over with a second account. Staff can block the account or take `apps.register` away with a role.
- A developer who is limited has to write to us to get rid of the app.
- Two API servers each write their own counts; they add up in the table.

## Amendment (2026/12/29): after the account is erased
That staff revoked or limited an app stays with the owner's logins when the account is erased, and comes back with the next account as a stand-in app (ADR 0019, amendment 2026/12/29).
