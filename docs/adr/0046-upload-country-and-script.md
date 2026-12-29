# 0046: Upload country and name script in review

- Status: accepted (owner decision of 2026/12/01)
- Date: 2026/12/01
- Builds on: 0039 (two approvals), 0042 (review queue order), 0043 (emote import)

## Context
Reviewers get uploads in many languages and from many places. To share the queue out (one reviewer takes Cyrillic names, another the Middle East) and to spot spam waves from one place, they need to know roughly where an upload came from and what script its name is in. Storing IP addresses for this is more than we need.

## Decision
- **Country, not IP.** At upload time (`POST /v1/emotes`) the API stores Cloudflare's `CF-IPCountry` header on the emote (`emotes.upload_country`, two upper-case letters). `XX` (unknown), `T1` (Tor), empty and malformed values are stored as none. The header is only read when the API trusts Cloudflare's headers (`CYEX_TV_TRUST_CLOUDFLARE=true`, as for `CF-Connecting-IP`), so a request that reaches the API some other way can't name a country. The IP is never stored. Imports (ADR 0043) run in the background and record no country; older uploads have none.
- **Region from a fixed table.** `crates/shared/src/review_hints.rs` maps countries to Europe, CIS, Middle East & North Africa, Sub-Saharan Africa, North America, Latin America, South Asia, East Asia, Southeast Asia and Oceania; a country in none of them is `OTHER`, no country is `UNKNOWN`. The table is code, not data, so it can change without a migration.
- **Script from the text.** The main script of the name and tags together (`emotes.name_script`) is worked out from Unicode blocks: the non-Latin script with the most letters when there is any, else Latin. Kana makes Han characters Japanese, hangul Korean. It is written on every write of the name or the tags, so it stays in sync; the migration fills it in once for existing emotes.
- **Staff only.** `uploadCountry`, `uploadRegion`, `nameScript` and `frameCount` (how many frames the picture has, so a reviewer can tell an animation that rests on its first frame from a still picture) on `Emote` are filled in only on `reviewQueue` items (needs `emotes.review`, or `emotes.review_personal` for the personal tab) and are null everywhere else. They are never part of REST or event answers.
- **Filters and counts.** `ReviewQueueFilter` takes `country`, `region` and `script`; `reviewQueueFacets(filter)` counts the read by region, country and script (each list ignoring its own filter) for the queue's chips.
- In the same change: a reviewer may reject or deny without a reason (`rejectEmote`, `reviewEmotes`, `reviewApprovals`; the uploader then sees the verdict alone), the ready reasons gain "Flashing or strobing (photosensitivity risk)", and `accountCosmetics` gives an account's name colour (`nameColor`, its most senior public role's colour; `withNameColor: true` also lists accounts with only a colour).

## Consequences
- The privacy policy says staff see the country an upload came from (from Cloudflare, not the IP).
- Self-hosted or local setups without Cloudflare record no countries; the queue then shows every upload as `UNKNOWN`.
- A country is coarse and a VPN changes it: it is a hint for sharing out work, never a reason on its own to reject.
