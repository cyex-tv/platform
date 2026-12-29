# 0099. A Discord role for subscribers

- Status: accepted (owner decision of 2026/12/26)
- Date: 2026/12/26
- Builds on ADR 0067 (Discord sign-in) and 0042 (subscriptions)

## Context

Every subscriber should get a role in the owner's Discord server, however they got the subscription, and lose it when it ends. Polar's own Discord benefit only knows people who paid at Polar, not gifts, codes or time given by staff. General role bots can't ask cyex.tv who subscribes.

## Decision

- **The worker keeps the role itself** through a Discord bot of ours. There is no gateway connection and no separate service, only a few REST calls.
- **Who holds it**: every Discord user linked to an account that `account_is_subscriber` counts, the same rule as everywhere else, leaving out blocked accounts and ones waiting to be erased. Nobody else holds it, so a role given by hand is taken away at the next check. Bots in the server are left alone.
- **When**: once a minute the worker compares who should hold it with the minute before and applies the difference, so linking, unlinking, subscribing and expiring show within about a minute. At start and once an hour it compares the server's whole member list, which catches people who joined later and changes by hand.
- **Failures** change nothing by halves: the member list is read completely before the first change. A failed round is logged and followed by a full check, with growing pauses up to an hour. Discord's own waiting times (429) are kept.
- **Settings** (worker only): `CYEX_TV_DISCORD_BOT_TOKEN`, `CYEX_TV_DISCORD_GUILD_ID`, `CYEX_TV_DISCORD_SUBSCRIBER_ROLE_ID`, all three or none. Without them nothing runs; with only some, the worker doesn't start and names the missing one.
- **What the bot may do**: Manage Roles, and the Server Members intent for the member list. It reads no messages. Nothing about the server's members is stored.
- **Privacy**: we already have the Discord user ID from linking. The policy now says that the role is set, and that it shows others in the server that someone subscribes.
