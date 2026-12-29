# 0093: Animated offline screens for subscribers

- Status: accepted (owner, 2026/12/23: limits, R2, own permissions, no approval)
- Date: 2026/12/23
- Builds on: 0036 (direct uploads), 0051 and 0054 (profile pictures, reports and blocks)

## Context
A subscriber can upload a short looping video or GIF that viewers with our extension or cyex deck see where the still offline picture is while the channel is offline. Files are far larger than anything else we take: up to 100 MB in, up to 4K out. Emotes and pictures are served from our own server through Cloudflare's tunnel; Cloudflare's terms ask for one of its paid services when video goes through its network, and R2 is one.

## Decision

### Limits
| | |
|---|---|
| Takes | `video/mp4`, `video/quicktime`, `video/webm`, `image/gif`, `image/png` (APNG too), `image/webp` (animated too), `image/jpeg` |
| File | up to 100 MB (104857600 bytes) |
| Length | 1 to 15 seconds for anything that moves (up to 15,5 s passes, cut at 15) |
| Size | 1280x720 to 3840x2160, either way round; any shape, shown whole with bars |
| Frame rate | output at most 30 |
| Sound | removed |
| Uploads | 5 in 24 hours, 1 in progress at a time |
| History | the last 3 |

Uploading needs a subscription (or the entitlement profile pictures use). No approval: a screen is live once converted.

### Storage and settings
A second store beside the emotes one, on R2: `CYEX_TV_MEDIA_S3_ENDPOINT`, `CYEX_TV_MEDIA_S3_BUCKET`, `CYEX_TV_MEDIA_S3_ACCESS_KEY_ID`, `CYEX_TV_MEDIA_S3_SECRET_ACCESS_KEY`, `CYEX_TV_MEDIA_S3_REGION` (default `auto`), and `CYEX_TV_MEDIA_URL`, the public address (`https://media.cyex.tv`). API and media worker read the same names. **With any missing the feature is off**: `myOfflineScreens.enabled` is false, uploads answer `501 offline_screens_off`, the lookup answers `null`, and nothing else changes.

Keys: `uploads/{id}` (staging, deleted after converting, and once more 90 minutes after the signed URL is over, because until then it takes the file again, and one begun in its last minute may take long to arrive) and `offline-screens/{sha256 of the upload}/` with `2160.mp4`, `1080.mp4`, `720.mp4` (only sizes the source reaches in width or height, so 3840x1600 has a `2160.mp4`; a source below 1920x1080 both ways gets `720.mp4` alone), `poster.webp` and `frames.webp` (six frames in a 3x2 sheet, each 320 wide, for staff). A still upload has the poster only. Served with `public, max-age=31536000, immutable`. The bucket's public domain must not serve `uploads/`.

### Files
H.264 High, 8-bit 4:2:0, no audio, fast start, at most 30 fps. Maximum rate 16, 6 and 3 Mbit/s for 2160, 1080 and 720. "Height" is the short tier name: the picture is fitted inside 3840x2160, 1920x1080 or 1280x720, keeping its shape, never enlarged. Transparent sources are laid on black.

### Media worker
`apps/media-worker`, its own container: job kinds `offline_screen.convert` (`{ "id": uuid }`) and `offline_screen.delete` (`{ "sha256": hex }`) and `offline_screen.forget_upload` (`{ "id": uuid }`), one job at a time, 10 minutes a try, lease 15. It runs ffmpeg as a separate program that is never given a network, credentials, or any file but its input and output folder. Steps: stream the upload to disk (never past the declared size), hash, refuse a blocked hash, sniff the format from the bytes, probe, check the limits, flash check, convert, upload the files, mark ready, make it current when `use_when_ready` and the account isn't restricted, trim the history to 3, delete the staging object. State goes `checking`, `converting` (with `progress`), `ready` or `failed`. The same bytes converted before are reused. Files are deleted and purged when no row names their hash, which a removal by staff sees to at once. The clean-up round deletes uploads never finalized.

`error_code` on a failed row: `unsupported_format`, `too_large`, `too_short`, `too_long`, `too_small`, `too_big`, `blocked`, `unreadable`, `convert_failed`, `restricted`.

### REST
- `POST /v1/me/offline-screen/uploads` `{ "size": int, "content_type": string }`: `201 { "id", "method": "PUT", "url", "headers": {..}, "expires_at" }`. Website session only. Errors: `offline_screens_off` 501, `subscription_required` 403, `offline_screen_restricted` 403, `too_large` 413, `unsupported_media_type` 415, `upload_in_progress` 409, `rate_limited` 429.
- `POST /v1/me/offline-screen/uploads/{id}/finalize`: checks the object is there with the declared size (HEAD, never read), queues the job, `202` with `MyOfflineScreens`. Errors as ADR 0036: `upload_missing`, `size_mismatch`, `upload_expired`, `already_finalized`, `not_found`.
- `GET /v1/offline-screens/{platform}/{channel_id}` (public, no credentials): `200 { "screen": null }` or
  `{ "screen": { "id", "animated", "width", "height", "duration_ms", "flashing", "poster_url", "files": [{ "height", "url", "bytes" }] } }`, files largest first. Null for an unknown channel, no screen, a lapsed subscription, a blocked account, or that platform switched off. Cached 30 seconds, then up to 60 stale, like `/v1/avatars/users`.

### GraphQL
```graphql
type Query {
  myOfflineScreens: MyOfflineScreens!
  accountOfflineScreen(accountId: String!): AdminOfflineScreen!   # users.view, offline_screens.remove or .restrict
  offlineScreenQueue(tab: OfflineScreenTab!, after: String, perPage: Int): OfflineScreenPage!   # offline_screens.remove or .restrict
  blockedOfflineScreens: BlockedPictures!   # offline_screens.remove
}
type Mutation {
  setOfflineScreen(id: String): MyOfflineScreens!             # null: none; history kept
  setOfflineScreenPlatforms(twitch: Boolean, kick: Boolean): MyOfflineScreens!
  deleteOfflineScreen(id: String!): MyOfflineScreens!         # also cancels one in progress
  reportOfflineScreen(id: String!, reason: String!): Boolean!
  removeAccountOfflineScreen(accountId: String!, id: String, reason: String!): Boolean!   # id null: the current one
  restrictOfflineScreenUploads(accountId: String!, reason: String!, until: String, removeCurrent: Boolean): AdminOfflineScreen!
  liftOfflineScreenRestriction(accountId: String!, reason: String): AdminOfflineScreen!
  liftOfflineScreenBlock(sha256: String!): Boolean!
}
type MyOfflineScreens {
  enabled: Boolean!  subscribed: Boolean!  current: OfflineScreen  history: [OfflineScreen!]!
  twitch: Boolean!  kick: Boolean!  blocked: AvatarBlock  uploadsLeft: Int!  limits: OfflineScreenLimits!
}
type OfflineScreen {
  id: String!  state: OfflineScreenState!  progress: Int!  errorCode: String  error: String
  animated: Boolean!  width: Int  height: Int  durationMs: Int  flashing: Boolean!  createdAt: String!
  posterUrl: String  files: [OfflineScreenFile!]!
}
type OfflineScreenFile { height: Int!  url: String!  bytes: Int! }
enum OfflineScreenState { UPLOADING CHECKING CONVERTING READY FAILED }
type OfflineScreenLimits {
  maxBytes: Int!  minDurationMs: Int!  maxDurationMs: Int!  minWidth: Int!  minHeight: Int!  maxWidth: Int!  maxHeight: Int!
  maxFps: Int!  history: Int!  uploadsPerDay: Int!  formats: [String!]!
}
type AdminOfflineScreen { current: OfflineScreen  shown: Boolean!  screens: Int!  restriction: AvatarRestriction }
enum OfflineScreenTab { RECENT REPORTED REMOVED }
type OfflineScreenPage { items: [OfflineScreenEntry!]!  next: String }
type OfflineScreenEntry {
  # RECENT and REPORTED have a screen; REMOVED (from the audit log) has only who, when and why.
  id: String!  at: String!  account: AccountSummary  screen: OfflineScreen  framesUrl: String  shown: Boolean!
  openReports: Int!  reasons: [String!]!  removedBy: AccountSummary  sha256: String  blocked: Boolean!
}
```
`Report` gets `offlineScreen: OfflineScreen` and the kind `OFFLINE_SCREEN`; resolving a report as actioned removes the screen, as with pictures.

### Moderation
`offline_screens.remove` (remove, block and lift the block) and `offline_screens.restrict` (stop and allow uploads), with the guards of the picture permissions: a reason, not the owner, not yourself, nobody at or above your role, audited, the user told why. A restriction cancels an upload in progress. Removal takes the screen from every account with the same bytes and blocks the hash.

### Clients
They look a channel up only when it is opened offline, send no credentials, never cover a stream or a past video, and leave the platform's own picture on any failure. `flashing` or reduced motion: the poster with a play button. They load the smallest file that covers the player's real pixels, 1080 at most unless the player is larger than 2200 px and `mediaCapabilities` says 4K plays smoothly.

## Consequences
- One new container and one bucket; emotes and pictures keep their paths, code and server.
- The hash is known only after the upload, so a blocked file is refused after its bytes arrived.
- Kick's channel page shows no offline picture today, so clients start with Twitch; the lookup answers for both.
