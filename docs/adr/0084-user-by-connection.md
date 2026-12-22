# 0084. Finding an account by a platform ID

Bots, the browser extension and other tools hold a Twitch, Kick or Discord user ID and want the cyex.tv account behind it (the same idea as 7TV's `userByConnection`). Until now only a channel could be found by ID (`GET /v1/channels/{platform}/{id}`), and only for Twitch and Kick.

## Decision

- `GET /v1/users/{platform}/{id}` (`twitch`, `kick`, `discord`) answers `UserByConnection`: the account summary (Snowflake ID, ADR 0027), `created_at`, `connections`, public `roles`, the `badge_id` and `paint_id` it shows, and `sets` (`twitch_set_id`, `kick_set_id`, `personal_set_id`; the `_id` names make the answer carry Snowflakes like every other set ID).
- `POST /v1/users/lookup` takes `{ "users": [{ "platform", "id" }] }`, up to 100 (the channel lookup's limit), in the order asked, each pair once. Unknown and hidden accounts are left out. Each pair costs one public read (like `/v1/sets/lookup`), so a batch can't beat the per-IP or per-key read limit.
- GraphQL `accountByConnection(platform: Platform!, platformId: String!)` returns the `AccountProfile` that `accountProfile` returns.

## Privacy

The lookup shows nothing the profile doesn't, and is built from the profile (`catalog::account_profile`), so a rule changed there changes here.

- An account the profile hides answers `404 not_found` (null in GraphQL), the same as an ID nobody has, so the answer never tells hidden from unknown. Hidden means deleted, or blocked now; a block that has run out counts as none (`accounts::ACCOUNT`).
- Linked platform IDs: Discord's ID shows, as on the profile (ADR 0067, amendment). A Twitch or Kick ID shows only for the platform asked, which the caller already holds; the ID of another platform stays private, so the lookup can't be used to turn a Twitch ID into a Kick ID. In GraphQL, as on `accountProfile`, only Discord's shows.
- Roles are the public ones only. Active sets and the personal set go through the same visibility rule as any set read (`visible_sets`): a set anyone may not open is left out.
- There is no per-connection visibility setting; every linked login shows, as on the profile.

## Caching

Public, same for everyone: `Cache-Control: public, max-age=15` with stale-while-revalidate, and an `ETag` (`304` costs no database read). The instance's read cache (5 seconds) is keyed `user:{platform}:{id}`, the user topic, so a `personal.updated` event drops it. A role, block, deletion, cosmetic pick or active set change is not pushed to this key and shows within the cache time, at most about 15 seconds plus the instance cache. Invalidating on those writes would add an outbox event to each; it was left out because the lookup tolerates a few seconds of delay and a hidden account stays hidden at the next read.

A read builds the profile (about a dozen small queries) once per instance every 5 seconds per ID at most, so a popular ID costs no more than a channel read. The batch is charged per ID for that reason.
