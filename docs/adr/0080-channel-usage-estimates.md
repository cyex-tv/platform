# 0080. Client-assisted emote usage estimates

Owners turn estimates on per channel. Only the owning site session can read, enable, pause or clear totals. A pause invalidates the ticket, clear deletes all totals, and a change of owner resets participation. This is separate from browser-local history.

One opted-in client counts fresh live cyexTV channel emote occurrences. Never send the line, author, viewer identity or a per-message event. Clients reuse rendered tokens. Inactive clients do no message counting. Reports are anonymous and unverified. Do not use estimates for rankings, payments or moderation. Filters, dropped batches, unavailable clients and handoffs cause gaps.

## Client contract

POST JSON to `/v1/usage/report` without authentication or cookies. Use a supported Twitch or Kick channel ID, never the login. Each tab keeps its own ticket in memory.

- Claim with `{"channel":"twitch:123"}` when live chat and the channel set are available. Wait the response's `retry` seconds plus random jitter when no ticket is returned. On transport failure discard pending counts and back off.
- If granted, send `{"channel":"twitch:123","ticket":"<uuid>","hits":[["123456789",3]]}` about every 22 seconds, even if hits is empty. Each pair contains a public emote ID as a decimal string and its positive count. Limit each batch to 256 unique IDs and 10000 per ID. Drain the batch once. Never replay or send parallel renewals.
- On success replace the ticket with the new one. Stop counting on loss of the ticket. On exit include `"leave":true` with the final batch. If a renewal is pending, release its returned ticket. A crashed reporter loses its lease after 55 seconds. Standbys check every 30–37 seconds, or 180–187 when disabled.
- Each successful renewal and the associated daily increments commit atomically under a PostgreSQL row lock. Only current active-set members are counted. Server receipt determines the UTC day. Keep today and 29 previous days. The normal worker sweep prunes older counts.

The internal dashboard calls `POST /v1/usage/dashboard` with `channel` and one of `read`, `start`, `pause`, `clear` as `action`. It receives enabled, active and daily totals. No reporter ticket is exposed to the site.
