# 0064: cyex deck cosmetics on cyex.tv

- Status: proposed (owner decision of 2026/12/11; the cyex-api side is waiting on the cyex deck chat)
- Date: 2026/12/11
- Changes: the "Separation from cyex.app" limits in AGENTS.md, rules 1 and 3, for this one feature (see "Boundary")
- Builds on: 0011 (cosmetics boundary), D17, 0021 (app sign-in)

## Context
The cyex deck has a cosmetics page with a switch on top: cyex.tv or cyex deck. Each side lists that product's cosmetics, and a pick saves at once. The owner wants the same switch on cyex.tv's Cosmetics tab, with deck cosmetics equippable from cyex.tv. Badges from both stay separate and stackable in chat: a person can wear a cyex.tv badge and a cyex deck badge at the same time.

The owner doesn't want a second sign-in: "both have to be linked to the same Twitch account". The cyex deck only supports Twitch, so a person's deck cosmetics belong to a Twitch user ID. On cyex.tv, that Twitch identity can be the account's primary or a secondary connection.

## Decision

### Who is who
- cyex.tv already proved that the account owns the Twitch identity through Twitch OAuth when it was linked. That proof is reused: cyex.tv vouches for the Twitch user ID, and cyex-api trusts cyex.tv as a partner.
- An account with no Twitch connection sees the deck side with one line and a link to connect Twitch.
- An account with several Twitch connections picks which one, like the deck's account picker.

### The link between the two APIs (server to server)
- Only the cyex.tv API talks to cyex-api; the website never calls cyex-api directly for this.
- Requests are signed with HMAC-SHA256 over method, path, timestamp and body, using a shared secret that lives only in the two servers' secret stores (`CYEX_PARTNER_SECRET` on both sides). cyex-api rejects requests older than 60 seconds and repeated nonces.
- cyex.tv only calls for Twitch IDs that are linked to the signed-in account, at the moment of the call.
- Endpoints, added to cyex-api under the deck module (additive, nothing existing changes):
  - `GET /badges/v1/partner/users/{twitchId}`: the badges the user owns (with `number` where it applies), which one is picked, and the cyex Plus state (picture, review, active or not).
  - `PUT /badges/v1/partner/users/{twitchId}/pick`: `{ "badge": "<id>" | null }` picks the one-time badge, with the same rules as the deck's own pick. The cyex Plus picture and its uploads stay in the deck and on cyex.app.
- cyex.tv shows cyex-api's own error text when a pick is refused.
- Rate limits: cyex.tv limits per account; cyex-api limits per partner key.

### On cyex.tv
- The Cosmetics tab gets a `cyex.tv | cyex deck` switch on top (cyex.tv first), like the deck.
- The deck side shows a chat preview with both badges, then the owned deck badges as a list (None first), as on the deck.
- A link "Get deck badges" goes to the cyex.app store.
- Previews on cyex.tv that show "how you look in chat" add the picked deck badge from the public `GET /badges/v1/users/{twitchId}`.

## Boundary
- AGENTS.md rule 1 ("no changes to cyex-api for cyex.tv work") and rule 3 ("cyex.tv's only contact with cyex.app is reading the public badge API") get one exception: these partner endpoints, built and owned by the cyex deck chat in cyex-api.
- Everything else stays as it is:
  - no shared database or Redis;
  - no shared accounts;
  - cyex.tv still can't break cyex-api, because the endpoints are rate-limited and read or write only the picked badge;
  - if cyex-api is down, the deck side says so and the rest of the tab works.

## Consequences
- One secret to rotate on both servers.
- The deck chat owns the endpoint and its tests.
- cyex.tv waits for it before shipping the deck side. Until then, the switch isn't shown.
</content>
</invoke>
