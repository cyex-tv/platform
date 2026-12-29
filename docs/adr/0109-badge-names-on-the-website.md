# 0109: The website has names of its own for badges

- Status: accepted
- Date: 2026/12/29
- Amends: ADR 0015

## Context

Badge names start with "cyex.tv" ("cyex.tv Founder"), so a chat client's hover says where a badge is from. On cyex.tv itself the prefix only takes up room.

## Decision

- Our own pages show a badge's name without the "cyex.tv" in front. Staff can give a badge another name for the website ("Name on cyex.tv" in the badge editor, 1 to 32 characters). It needs the permission that changes badges.
- These names are apart from the badge: a table of their own (`badge_site_names`), a query (`badgeSiteNames`) and a mutation (`setBadgeSiteName`). `Badge`, `GET /v1/cosmetics`, the events and every other read of a badge are unchanged and never carry them.
- **They are not the badges' names.** Third-party apps show `Badge.name` and `Badge.tooltip`. The schema says so at the query, the type and the field.
- Previews of a chat on the website keep the real name and tooltip, since they show what chat shows.

## Consequences

- The names can be read by anyone who asks the query, because the website uses the public API.
- Text the server writes (link previews, stored notifications) has the real name. The website shortens it where it shows it.
