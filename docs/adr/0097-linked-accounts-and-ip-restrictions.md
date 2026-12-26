# 0097: Possible alt accounts and IP restrictions

- Status: accepted (the owner's request, 2026/12/26)
- Date: 2026/12/26
- Amends: 0010 (permissions), 0046 (no IP addresses stored), 0072 (restrictions)

## Context
The owner wants staff to see which accounts are probably the same person's on an account's admin page, and to restrict an IP address for a time or for good from there. Both need permissions of their own. Until now no IP address was stored anywhere in the database.

## Decision

### What is stored
- `account_seen`: per account, the **IP addresses** and **browsers** it was used from, with the first and last time and the browser label. An IPv6 address is kept as its /64, the network one connection gets.
- A browser is known by a cookie, `cyex_tv_browser`: a random value set at sign-in for a year, HttpOnly, sent only to `/v1/auth` on the API. The table holds its SHA-256. It signs nobody in, and signing out leaves it.
- Only website sessions count. Apps and API tokens are left out: a bot's server would link everybody it acts for.
- An address is written at sign-in, and at most hourly while a session is used.
- Rows go **90 days** after the last use, and with the account when it is erased. The account's own export lists its addresses. The privacy policy says all this.

### What counts as a link
| Shared | Says |
|---|---|
| The same browser, or a Twitch, Kick or Discord login that was first on the other account (`identity_ledger`, ADR 0082) | Strong |
| The same address and browser version, at most 5 accounts on the address | Likely |
| Only the address, or a busy address | Possible |

It is a hint for a person to judge. Nothing is restricted automatically. No fingerprinting (canvas, fonts, screen) is used.

### Restricting an address
Three kinds, each with a reason, for a time or for good:
- `NEW_ACCOUNTS`: nobody can make an account from it. The mild one, for shared networks.
- `UPLOADS`: no uploading or importing.
- `SIGN_IN` ("Full block" on the page): no making an account, no signing in, no uploading, and a session used from it counts as signed out. The session itself stays, so it works again elsewhere and after the lift.

Public pages and the public API always answer, so chat clients on that network keep showing emotes. One address at a time, no ranges: a range hits strangers. Private and shared (CGNAT) ranges are refused.

### Permissions
- `users.linked_accounts`: possible alts and the account's addresses.
- `users.restrict_ips`: the account's addresses, and restricting them.

Neither is part of another permission, and no role gets them by the migration: addresses are personal data, so an owner decides who sees them.

### Guards
- Staff can't see the addresses or alts of an owner or of someone at or above their own highest role, and such accounts are left out of other accounts' lists.
- Nobody restricts the address they are using. An address used by an owner or by someone at or above the staff member's role is refused (`staff_address`). An owner is never stopped by a restriction.
- Placing and lifting is audited with the restriction's ID, its kind, reason and end, never the address: audit rows are kept forever.
- A restriction is deleted 90 days after it ends.

## Alternatives
- **Storing only a hash of the address:** links would work, but staff couldn't restrict or recognise one, and an IPv4 hash is undone in minutes anyway.
- **Browser fingerprinting:** wrong often enough to accuse the wrong people, and hard to justify under the FADP and GDPR.
- **Blocking at Cloudflare:** also cuts off public reads, and needs an API key with that power on the server.

## Consequences
- A mobile network or a school can share one address between many people. The page shows how many accounts use it.
- A VPN gets around an address restriction. The browser link still holds until the cookie is cleared.
- Links build up from the deploy on; there is nothing to look at before it.
- Every signed-in request does one more indexed read.
