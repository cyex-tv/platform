# 0115: Badge files up to 24 MB, for everyone

- Status: proposed
- Date: 2027/01/01
- Amends: 0025 (badge uploads), 0031 (limits per role), 0036 (direct uploads), 0103 (how large a file the check takes)

## Context

A badge file could be 8 MB, or up to 16 MB when a role said so. Long animated badges come out larger than that from the tools people draw them in. The owner: 24 MB by default, and no number per role, since a different file size for one role makes little sense.

## Decision

- **A badge file may be 24 MB** (24 × 1024 × 1024 bytes) for everyone who may upload badges. An operator can still change the number with `CYEX_TV_LIMIT_BADGE_MAX_BYTES`.
- **`badge_max_bytes` is no longer a role limit.** `setRoleLimits` answers `bad_limit` for it, it is gone from `roleLimits`, `limitDefaults` and `limits.account`, and a migration takes it off the roles that had it. `CYEX_TV_LIMIT_ROLE_BADGE_MAX_BYTES` is not read any more. Side and frames of a badge can still be set per role.
- **Paints, emotes and profile pictures keep their sizes.** Each upload route now cuts a body at its own largest file, so the larger badge doesn't let anyone send more elsewhere.

## Consequences

- Nobody loads the large file. What chat, the site and the shop show are the files made from it, with the same caps as before (512 KB for a chat size, 8 MB for the animated original).
- The caps on sides, frames, length and pixels together are unchanged, so a larger file isn't more pixels to decode.
- All uploads being read share 64 MB of memory. Two badges of 24 MB fit at once; a third waits up to 10 seconds and is then asked to try again. Only staff with badge permissions upload badges.
- A proxy in front of the upload host has to let 25 MB through.
