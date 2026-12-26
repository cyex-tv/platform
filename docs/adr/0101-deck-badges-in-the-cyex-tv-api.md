# 0101. cyex deck badges in the cyex.tv API

- Status: accepted (owner, 2026/12/26)
- Changes: 0011 ("cyex.tv never stores, serves or changes cyex deck badges") and limit 3 of "Separation from cyex.app" in AGENTS.md and PLAN.md: this API now reads the public badge API too and answers from it.
- Builds on: 0025 (size ladder), 0035 (bulk reads), 0064 (deck cosmetics on cyex.tv)

## Context
Chat clients read cyex.tv's badges from `api.cyex.tv` and cyex deck's from `api.cyex.app/badges/v1`: two hosts and two shapes for the same thing. The owner wants all badges in the cyex.tv API, in the same shapes, with the old API left as it is until everything has moved. The documentation of the deck badges stays on the deck's website.

## Decision
- `GET /v1/deck/badges` is the catalog. `GET /v1/deck/badges/users?platform=&ids=` says who shows which: up to 100 chatters, or everyone when `ids` is left out (the old API's one call for chat clients, still the cheapest way). GraphQL has the same as `deckBadges` and `userDeckBadges(platform, userIds)`.
- Deck badges stay a list of their own, not entries in `/v1/cosmetics`: someone can show a cyex.tv badge and up to two deck badges at once, `UserCosmetics` has room for one, and clients in use would start drawing badges they don't expect.
- The shapes follow cyex.tv's badges: `name`, `tooltip`, `image.files[]` with `name`, `format`, `width`, `height`, `is_static`, `url` and `mime`, `platform_user_id`, `badge_id`, lists instead of maps, errors as everywhere. What differs, because the source differs:
  - `id` is the deck's name for a badge (`founder`), kept so both APIs can be matched while clients move.
  - Pictures are PNG and animated WebP, not WebP and AVIF, so `format` is an enum of its own.
  - No `created_at`, `updated_at`, picture `id` or byte `size`: the old API doesn't tell, and nothing is made up.
  - `number` and a wearer's own `image` exist here only.
- **cyex-api stays the source for now.** Each API instance reads its public `/badges` and `/users` every 5 minutes, with `If-None-Match`, keeps them in memory and answers from there. No request here causes one there. While it is down the last copy keeps answering; an instance that has never read it answers `503 unavailable`. `CYEX_DECK_BADGES_URL` sets the address, `off` stops the reading.
- Picture addresses still point to `api.cyex.app`. Clients use `url` as given, so they can move later without a change here.
- Nothing changes in cyex-api. Buying, uploading, reviewing and picking stay there.

## Later
The rest of the move is the owner's to start: the badges, holders and pictures into cyex.tv's own database and storage, then sales and uploads, then switching the old API off. The routes and shapes above stay the same through it.

## Consequences
- A change on cyex.app shows here up to 5 minutes later, plus the cache time of an answer.
- cyex deck, the extension and the deck's website keep reading the old API until each is moved.
