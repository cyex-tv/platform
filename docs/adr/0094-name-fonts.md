# 0094. Name fonts

- Status: accepted
- Extends ADR 0015 (badges and paints), ADR 0047 (subscriber-only cosmetics)

## Context

Subscribers should be able to show their username in another font, in the extension, in cyex deck and in any other client that adds support. It has to stay light: no client ships the fonts, and nobody downloads one that isn't used in the chat they read.

## Decision

- **A short fixed list**, kept in code: an ID, a name and the file. Staff don't upload fonts and nobody owns one: every subscriber may use every font. That needs no entitlements, shop items or review.
- **One pick per account**: `cosmetic_selections.font_id`, beside the badge and the paint. Without a subscription it doesn't show; the pick stays and shows again with the next one.
- **Colour stays with the paint.** A font changes the shape of the name only, never its size, line height or colour.
- **Files**: WOFF2 with A-Z, a-z, 0-9 and `_` only, one weight, on the CDN under a folder with their hash, cached for good. A new version is a new address. `apps/api/assets/name-fonts/build.py` makes them (Python with fontTools, on a developer's machine only) and brings every font to the same lines, so no client needs a size per font: small letters 0.54 of the font size tall, capitals and digits 0.70, all on the baseline; stems, tails and the underscore level with those of ordinary text. One factor per font can't do that: matched by its small letters, Script had capitals 45% taller than Bubble's. So small letters, capitals and digits each get one factor per font, stems and tails get shorter or longer until they reach 0.75 and -0.22, a letter still off its line is brought to it on its own, and capitals that shrink a lot get their stroke back. The same character differs by at most 5% between fonts. Exceptions: Metal's lowercase are small capitals, so they have no stems or tails, and the ear of Elegant's g sticks out. Pixel keeps one factor and gets whole pixels, because its letters share a grid. The script checks every character and stops when one is off. The picker draws them all at one size on one line too; the API puts them on the CDN when it starts.
- **Names outside those characters** (localised display names) keep the client's own font as a whole, never half of each.
- **API** (additive): `fonts` in `GET /v1/cosmetics`; `font_id` in `GET /v1/cosmetics/users`, `user.cosmetics_updated` and GraphQL. A client that doesn't know them changes nothing.
- **Clients** load a font the first time a chatter in view shows it, from the catalog's URL on cyex.tv's own CDN, and have a switch to turn name fonts off. Until it has loaded the name shows in the normal font.
- **Licences**: only fonts whose licence allows changed copies to be served (SIL OFL, Apache 2.0). Each licence text is served beside the files, and a font with a reserved name gets another one in our copy.

## Consequences

- Adding a font is a pull request and a deploy.
- A line must not change height when a font arrives: the files share one ascent and descent, and a client that draws names inline gives them `line-height: 0` (measured: no change in 1.620 mixes of font, size and line height).
- Names in some fonts are harder to read; mentions, search and copying still use the plain text.
