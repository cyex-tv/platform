# 0069: Name clash check

- Status: accepted (owner decision of 2026/12/11: only if light, no request storms to other platforms)
- Date: 2026/12/11
- Builds on: 0043 (emote import), 0035 (caching)

## Context
Chat matches emotes by name. When a channel uses `Pog` in its cyex.tv set and also has `Pog` on 7TV, BTTV or FFZ, two emotes answer to one word and the viewer sees whichever client wins. Owners want to find these before chat does. Reading other providers on every page view would send their servers requests we can't bound, so the check has to be small and asked for.

## Decision
- **On demand only.** Nothing is read until someone presses "Check names" on a set's page. There is no background job and no check on page load. `setNameClashes(id)` needs the right to edit the set's emotes; global and event sets can't be checked.
- **At most 6 outbound calls per check:** a channel set and a global set for each of 7TV, BTTV and FFZ. BTTV and FFZ only know Twitch channels, so a Kick channel costs 2. The calls go through the importer's fetcher (same host list, size cap and timeouts).
- **Every answer is cached, failures too**, so a provider that is down isn't asked again at once: channel sets for 5 minutes (as the importer reuses a lookup), global sets for an hour, shared by every account.
- **20 checks an hour per account.**
- **Exact names.** Names compare exactly, capitals included, as chat matches them. No fuzzy matching.
- **Twitch's and Kick's own emotes aren't compared.** Neither has a public list that needs no token of the channel. The answer says so.
- **A set shown in no channel** has nothing to compare, and says so. With several channels, a Twitch one is used.
- A provider that can't be read is named in the answer and its names are left out, instead of failing the whole check.

## Consequences
- Other providers see a bounded, cached trickle of requests, never one per page view.
- An answer may be up to 5 minutes old (an hour for globals).
- A clash on a Twitch or Kick native emote isn't found.
