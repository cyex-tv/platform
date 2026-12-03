# 0051: Custom profile pictures for subscribers

- Status: accepted
- Date: 2026/12/03

## Context
Every account shows the picture of the Twitch or Kick account it goes by. The owner wants subscribers (ADR 0047, 0049) to upload a cyex.tv picture of their own, still or animated, shown on the platform and served to chat clients, which let each viewer switch between the platform picture and the cyex.tv one (the switch is the client's; the API serves both). Requirements of 2026/12/03, with the owner's answers: a new picture shows at once (no review queue); when the subscription ends the picture is hidden and the account falls back to its connection's, and the pictures come back on resubscribe; staff can remove a picture and restrict an account from uploading; pictures are drawn as rounded squares everywhere.

## Decision

### Media
- **Accepted:** what emote uploads accept (PNG, APNG, GIF, WebP, JPEG), sniffed from the bytes on the server. Fixed rules, like the emote rules (ADR 0031) and unlike badge and paint limits: an avatar is a user upload and every subscriber gets the same, so no role or variable changes them (`cyex_tv_media::AvatarRules`): at most 8 MB, sides up to 2048 px, 250 frames, 15 seconds a run, 50 fps (frames under 20 ms show for 100 ms, as everywhere), and width × height × frames up to 150 million pixels.
- **Square, no editor:** a non-square picture is centre-cropped to a square on the server, every frame the same (`Profile::crop_square`). The settings hint says so.
- **Sizes** (`Profile::AVATAR`): 32, 64, 128 and 256 px squares (`1x`, `2x`, `4x`, `8x`), all from one 256 px master (a smaller picture is scaled up, so every size is the size its name says). An animated picture gets an animated WebP at each size plus its still first frame (`_static`). Animated WebP at a size is at most 2 MB, checked at upload by encoding the largest size (`too_large` with the media crate's message), so every size of an accepted picture animates. AVIF only where ADR 0012 keeps it (smaller than the WebP).
- **Keys:** content-addressed, `avatars/{sha256}/{1x|2x|4x|8x}[_static].{webp|avif}`, `public, max-age=31536000, immutable`. The original is kept at `originals/avatars/{sha256}` (not public) so a picture can be made again.
- **Worker:** job `avatar.transcode` (`{ avatar_id }`) runs the emote pipeline at the avatar profile, writes WebP first and marks the picture `ready`, then AVIF. A decode or limit failure marks it `failed` with the media crate's message; an encoder error is retried.

### Sharing and deletion
- The same bytes uploaded by two accounts share one set of objects (one sha256). **Deletion is reference-counted**: the worker job `avatar.delete` (`{ sha256 }`) deletes the objects and purges their CDN URLs only when no `account_avatars` row has that sha256 any more, checked under an advisory lock on the hash in the same transaction that decides. A user removing a picture, the 6th upload dropping the oldest, and erase all queue it.
- **Staff removal is a takedown of the content**: every account's picture with that sha256 is removed (each owner notified), then the job runs with `force: true`, so the files go even if an upload of the same bytes raced in. Like emote takedowns (one file, every emote on it), the content goes for everyone only when staff remove it.

### Data (migration `20270114000101_profile_pictures.sql`)
- `account_avatars` (id, account_id → accounts ON DELETE CASCADE, sha256, mime, width, height, frame_count, animated, state `processing`|`ready`|`failed`, error, variants jsonb, created_at). At most 5 per account: the insert locks the account row, and when there are 5 the oldest `failed` one, else the oldest that isn't current, is deleted in the same transaction (its files then go through `avatar.delete`).
- `accounts.current_avatar_id` (nullable, → account_avatars ON DELETE SET NULL; null = "Use my Twitch/Kick picture") and `accounts.avatar_animated` (boolean, default true: the animated version shows).
- `avatar_restrictions` (id, account_id, until nullable = permanent, reason, created_by, created_at, lifted_at, lifted_by). Running = not lifted and `until` null or in the future. One running at a time: placing a new one lifts the old one.
- Erase (`privacy::erase_account`) deletes the account's pictures and restrictions, queues `avatar.delete` for each hash, and clears `current_avatar_id`; `lifted_by`/`created_by` of others' rows are set to null.

### Effective picture and reads
- **Effective picture** (one SQL expression, `reads::summaries` and the per-user lookup): the current custom picture when it is `ready` and the account is a subscriber now (`account_is_subscriber`, the rule badges and paints use, so a role with subscriber limits counts and owners count only through such a role); else the picture of the identity the account goes by. Nothing is cached in the database: lapse is a time comparison at read time.
- **Additive fields:** `AccountSummary` (and so every list, search row, profile head, editor list, notification actor) keeps `avatar`, now the effective URL (the 128 px file, animated or still per `avatar_animated`), and gains `avatarCustom` (`CustomAvatar { animated, staticUrl, animatedUrl, sizes: [{ size, staticUrl, animatedUrl }] }`, null when no custom picture shows) and `avatarPlatform` (the connection's picture). URLs are built from `CYEX_TV_CDN_URL`, set once at start (`cyex_tv_db::avatars::set_cdn_base`) because summaries are made in many places with no state at hand.
- **REST for the extension:** `GET /v1/avatars/users?platform=TWITCH&ids=1,2` (up to 100 IDs, wildcard CORS like every `/v1` read, `public, max-age=30, stale-while-revalidate=60, stale-if-error=600`, ETag): `{ users: [{ platform_user_id, platform_url, custom: CustomAvatar|null, animated_preferred }] }`, only users with a cyex.tv account. A client shows `custom` (animated or still by its own switch, falling back to the account's preference), else `platform_url`, else its own platform's picture.
- **Staleness:** after a subscription ends the lookup answers without the custom picture within 30 s (90 s from a shared cache serving stale while it revalidates); the website's GraphQL reads are not cached. After a staff removal the picture's files are deleted and purged from the CDN at once (the job runs within seconds), so the old URL stops working right away; a lookup answer cached before it may still name it for up to 90 s, and a client then falls back on the image error. Query URLs can't be purged by URL (ADR 0035 notes), so nothing here is held longer than the existing public read TTL, and no permission or subscription decision is cached.

### Upload
- `POST /v1/me/avatar` (multipart, field `file`; the cosmetic upload's body limit and form rules) and GraphQL for the rest. Needs a signed-in session without app scope, a running subscription (`subscription_required`, the existing code), no running restriction (`avatar_restricted`, new), and at most 10 uploads an hour per account (`rate_limited`). The bytes are probed under the avatar rules before anything is stored; an animated picture's largest size is encoded once to check its cap. The new picture is marked `use_when_ready` and becomes current the moment its files are made (at once when another account's same bytes are ready), so the previous picture keeps showing meanwhile instead of the connection's; a failure leaves it as it was. Picking a picture (or none) clears a waiting upload's mark: the later choice wins.
- The same bytes uploaded again by the same account reuse its row (moved to the front, made current) instead of taking a slot.

### Moderation
- `avatars.remove`: remove a user's current custom picture (and so its content everywhere), reason required, audited `avatar.removed`, the owner notified `account.avatar_removed` (always on; "Staff removed your profile picture. Your Twitch or Kick picture shows instead." with the reason, so the remove dialog says the reason is shown to them). The account falls back to its connection's picture.
- `avatars.restrict`: stop an account uploading, for good or until a time (the same 10-year cap and time format as other restrictions), reason required, audited `avatar.restricted` / `avatar.restriction_lifted`; optional `removeCurrent` removes the current picture in the same step (with `avatars.remove` too). The admin account page (Moderation tab, "Profile picture" box) shows the current picture with Remove picture, and "Picture uploads" as a switch like the other restrictions: on opens the same length-and-reason dialog, off lifts; the running one shows who, when, why and until. The user sees "You can't upload profile pictures until 2026/12/24" or "You can't upload profile pictures anymore" in the settings tab; their existing pictures stay unless staff also removed them.
- The same guards as other restrictions: not the owner, not yourself, not an account at or above your highest role.
- Both permissions are new and granted by migration to every role that holds `users.restrict` today, with that role's effect.
- **Reports:** reports only support emotes (`reports.emote_id NOT NULL`); a profile-picture report kind is a schema change of the reports flow that the owner should decide. Left out of this ADR; staff act from the admin account page.

### Website
- One `Avatar` component draws every account picture as a rounded square (the small radius token `--radius`, 3 px, at every size), and honours `prefers-reduced-motion` by using the still file when it has one.
- Own profile: a camera button on the picture's corner (owner only, a real button, keyboard reachable) opens the file picker, shows progress on the picture, then the new picture; errors are toasts.
- Settings tab "Profile picture" (`/users/{id}?s=avatar`, owner only): the current picture large (both variants when animated), the last 5 to switch back to with one click, "Use my Twitch/Kick picture" (names which connection), Upload, Remove per picture, "Show the animated version", the limits in one hint line, when each was uploaded, and the not-subscribed and restricted states.

## Consequences
- Reads that list accounts now evaluate `account_is_subscriber` for accounts that have a current custom picture (a partial index keeps that set small).
- The `avatar` string of an account can now be a cyex.tv CDN URL instead of a Twitch or Kick one; clients that drew it already keep working.
- Not built yet: report kind for profile pictures (owner decision), blocking a removed hash from being uploaded again.
