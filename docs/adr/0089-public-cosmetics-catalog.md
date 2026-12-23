# 0089. The cosmetics catalog lists everything

- Status: accepted (owner, 2026-12-23)
- Changes ADR 0015: the public reads and events no longer leave out unreleased cosmetics.

## Context

`GET /v1/cosmetics` and GraphQL `cosmetics` listed only released cosmetics (held, worn or on sale) and gave cosmetics staff the rest. Outside tools that show every badge and paint could not get a full list. Hiding the rest kept little secret: they can be seen on a staff profile.

## Decision

- `GET /v1/cosmetics`, GraphQL `cosmetics` and the counts list every badge and paint, the same for every caller. The REST answer is one public, shared-cacheable copy; the staff-only answer is gone.
- The `cosmetics` topic and webhooks tell every change, so `cosmetic.created` goes out when a badge or paint is made.
- `cosmetic.released` keeps its meaning: once ever, the first time the cosmetic is held, worn or on sale.

## Consequences

- A badge or paint is public the moment staff create it. A surprise drop has to be created when it may be seen.
- Shop items stay as they were: hidden and scheduled items are still for staff only.
- Cosmetics made before this change send no `cosmetic.created`; clients get them with their next read of the catalog.
