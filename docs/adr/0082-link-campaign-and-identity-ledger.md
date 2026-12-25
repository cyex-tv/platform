# 0082. Free days for linking another platform, once per login

Builds on [0060](0060-campaign-trigger-rules.md) (trigger rules) and [0081](0081-instant-campaign-gifts.md) (free days at once). Linking a second platform to an account should be thanked with 14 free subscription days, given at once, with no card and nothing renewing. It must not be repeatable: unlinking and linking again, moving a login to another account, or deleting the account and making it again must not give the days twice.

## Decision

- **A ledger of every login ever connected.** `identity_ledger` holds one row per Twitch, Kick or Discord login that was ever on an account: a SHA-256 of `<platform>:<platform user id>`, the first account it came to, and how many times it was linked. A trigger on `identities` writes it on every insert, so every sign-in and link path counts. Unlinking a login or erasing the account leaves the row. The migration fills it from the identities there are now. No names are kept, and the privacy policy says why the hash stays.
- **Two fields on the `account.linked` rule event.** `first_link`: this login was never connected before, on any account. `moved_identities`: how many of the account's logins were first connected to another account (moved over, or the account was deleted and made again).
- **The campaign.** The migration seeds the campaign "Link another platform" (14 days, `subscription_days`, trigger `rules`, on, no end) and the rule `platform-link`: `account.linked` with `first_link = true` and `moved_identities = 0`, once per account. Staff can change the headline, the days or the window, or switch either off, in the admin page.
- **Once.** The account gets the days at most once (one claim per account and campaign, and the rule fires once per account). A login gives them at most once (`first_link`). An account rebuilt from an old login gets nothing (`moved_identities`). The days stack after the account's running time, as every gift does.
- **The thank-you.** Linking ends in a sign-in redirect, so the site isn't open when the days are given. Offers now carry `claimedAt`; on the next visit the site thanks for days given in the last day that weren't put away, and the thank-you puts the offer away on the server so no other visit or device thanks again.

## Not now

Offering the campaign to people before they link (a "link Kick for 14 days" banner). Rule campaigns are offered only once a rule opened them; an advertised rule campaign needs its own design.

## Amendment (2026/12/25): the import campaign counts a login once too

An `emote_import` campaign (ADR 0056) was claimed once per account, so a login moved to a new account could open it again. It now stays closed for an account one of whose logins was first connected to another account that claimed that campaign. A login that came from an account that never claimed it still counts.

## Amendment (2026/12/26): the logins of a claim are kept

The ledger names only the first account a login came to, so it said nothing about a login that had moved before the campaign was claimed. `campaign_claim_logins` now holds, per campaign, the hash of every login the account had when it claimed. An import campaign stays closed for an account with one of those logins from another account. Same data and same reason as the ledger (a hash, no name, kept after the account is erased); the privacy policy names it.
