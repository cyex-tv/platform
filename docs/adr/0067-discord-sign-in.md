# 0067: Discord sign-in

- Status: accepted (owner decision of 2026/12/11)
- Date: 2026/12/11
- Builds on: 0009 (accounts and identities)

## Context
The owner wants people to sign in with Discord as well as Twitch and Kick. It has no other use yet; Discord role integrations may come later.

## Decision
- **Discord is a platform for identity only.** It is one more `Platform` value, so sign in, link and unlink use the existing flow and rules (one Discord per account, never the last identity left). It never gets a channel, set or emote feature: `Platform::has_channel` is false for it, the sign-in flow makes no channel row, and the `channels` table keeps its Twitch and Kick check.
- **Scope `identify` only**, authorization code with PKCE S256 plus the client secret. The user's ID, username, display name and avatar hash are read once; the token is revoked straight after, as for the others. No email, no servers.
- **Private**: a Discord handle is not shown on public profiles or in search, is not found by `searchAccounts`, and cannot be used to add an editor, send a gift or look someone up (`find_by_login` answers nothing for it).
- **Optional by configuration**: `CYEX_TV_DISCORD_CLIENT_ID` and `CYEX_TV_DISCORD_CLIENT_SECRET`, both or neither. Without them `/v1/auth/discord/login` answers 503, and the new public query `signInPlatforms` leaves Discord out, so the site shows no Discord button.
- Migration `20270201000101_discord_identity.sql` lets the identity, sign-in state, hold and display-platform checks hold `discord`.
