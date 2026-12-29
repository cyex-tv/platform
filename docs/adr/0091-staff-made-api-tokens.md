# 0091: API tokens staff make for people

- Status: accepted (pending the owner's review)
- Date: 2026/12/23
- Amends: 0028 and 0029 (console tokens), 0010 (permissions)

## Context
A person's own API token lasts 3 days, there is one at a time, and any sign-out ends it. The owner wants staff to be able to give someone tokens that last until a set date or for good, several per account, without touching the person's own token. People see them in their account settings with the expiry, and can revoke but not renew them.

## Decision
- A table of its own, `issued_tokens`, not `sessions`: sessions slide, end together and are listed as sign-ins; these do none of that.
- The permission `users.api_tokens` makes, lists and revokes them: `createIssuedToken`, `accountIssuedTokens`, `deleteIssuedToken`. The admin role gets it. At most 20 per account. It reaches the holder's own account and those below their highest role, never an owner's (`not_below_you`, `owner_protected`, as for restrictions).
- **Staff never see the token.** They choose a name and an expiry. The account's owner is told, and shows the token once on the website (`revealIssuedToken`); only its hash is kept from then on. Otherwise anyone with the permission could act as any user.
- A token acts as the account, **without staff permissions**, as app tokens do. A token that may never expire shouldn't be able to run the site. The website-only actions stay closed to it.
- The owner revokes with `revokeIssuedToken`, on the website. Nobody can renew one or show it again; staff make another.
- It ends when it is revoked, when it expires, when the account is blocked and when the account is deleted. Signing out, "Sign out everywhere" and making a 3-day token leave it alone. With the token itself, signing out ends only that token.
- Making, showing and revoking are audited, never with the token. The account's owner hears when staff revoke one, too (`account.api_token_revoked`). Expired ones stay listed for 30 days.
- The 3-day token gets a Revoke button. It stays one at a time.

## Alternatives
- **Show staff the token to pass on:** simpler for them, but it would travel through chats, and staff could use it themselves.
- **Longer console tokens:** they would share the one-at-a-time rule and end with every sign-out.

## Consequences
- A leaked token without an expiry works until someone revokes it. "Last used" and the audit log help to spot that.
- "Sign out everywhere" doesn't end these tokens; the account page says so.
