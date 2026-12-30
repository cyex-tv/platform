# 0111: Changed cosmetics show in chat right away

- Status: proposed
- Date: 2026/12/30
- Amends: ADR 0005 and 0015 (when `user.cosmetics_updated` is sent), ADR 0050 (a subscription that starts is told)

## Context

A changed badge, paint or name font is pushed to everyone who follows the chatter, but chat could still show the old one for up to ten minutes. The extension looked a chatter up first and followed them afterwards, so a change in between was missed. A subscription that started, a block and an unlinked login sent nothing. Every lookup read the database, whoever had just asked the same.

## Decision

**Follow, then ask.** The extension follows a chatter before it looks them up, always asks the API, and lets an event win over an answer that was on its way. In a chat with more than 400 people talking it lets go of who talked longest ago. What it tells the server about chatters goes out in paced batches, within the 10 frames a second a connection may send.

**Kept answers.** Each api instance keeps what a chatter shows for up to 30 seconds and drops it when their event comes by. This has its own bounded store, so made-up IDs can't push out sets or channels.

**Few reads at once.** Four lookups read the database at a time and 256 wait up to 2 seconds. The rest get `503 busy` with `Retry-After`. The avatar lookup has the same cap. The extension waits 5 to 7 seconds after a failed lookup.

**Limited changes.** An account's look changes at most 30 times at once, and then every 2 seconds, whoever changes it and with whatever app. The limit of 300 an hour stays. The website waits for its turn and saves only the newest pick, so someone trying out many quickly sees no error.

**Every change is told.** The event is also sent when a subscription starts, when an account is blocked or unblocked, and for a login that is unlinked. A blocked account goes out as showing nothing, and a restored one only with what it may show now.

## Consequences

- No new requests, fields or events. `GET /v1/cosmetics/users`, `GET /v1/avatars/users` and `userCosmetics` can answer `busy`, and `selectCosmetics` can answer `rate_limited` sooner.
- A subscription that runs out still sends no event. It shows on the next lookup, ten minutes on at most in an open chat.
- Clients that look up first and follow later keep the old gap. The docs say which order to use.
