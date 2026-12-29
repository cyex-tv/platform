# 0043: Importing your own emotes from 7TV, BTTV and FFZ, and stricter personal use

- Status: accepted (owner decisions of 2026/11/30)
- Date: 2026/11/30
- Builds on: 0039 (two approvals per emote), 0041 (uploader karma), 0042 (review queue order), 0038 (personal set slots)

## Context
People arriving from 7TV, BTTV and FFZ have uploaded emotes there already. The owner wants them to bring their own emotes in at sign-up without uploading each again, keeping what those sites decided where it maps. With more emotes coming in at once, the owner also tightened personal use for every emote.

## Decision

**Whose emotes**
- An account imports only emotes it uploaded on the provider. Ownership: the provider's owner record is linked to a Twitch or Kick account the account signed in with here (its verified identities). It is looked up again when an import starts (no cached answer), and each emote's owner field is checked against the provider user found. Nothing about other people's emotes is stored: anything else in a provider's answer is dropped while it is read.
- **7TV** (Twitch and Kick): `POST https://7tv.io/v4/gql`, `users.userByConnection(platform, platformId) { id connections ownedEmotes {...} }` for every linked identity; the connection must be listed on the user, and an emote counts when its `ownerId` is that user.
- **BTTV** (Twitch only): `GET https://api.betterttv.net/3/cached/users/twitch/<id>`, `channelEmotes` uploaded by the channel's own BTTV user, and `sharedEmotes` rows whose uploader's `providerId` is the same Twitch account. Emotes someone uploaded and only shared into other channels aren't reachable without BTTV's private API; the source says so in a plain note.
- **FFZ** (Twitch only): `GET https://api.frankerfacez.com/v1/user/id/<twitchId>`, then `/v1/emotes?owner=<name>&private=on&per_page=200&page=N` (at most 6 pages); an emote counts when `owner._id` is that FFZ user.
- Calls are made by the api, never the browser: a descriptive User-Agent, 10 s timeouts, no redirects, only those hosts over HTTPS, answers read up to 4 MB. Lookups go one account at a time and are reused for 5 minutes for the sources list and the preview. A 429 or 5xx reads as "provider unavailable".

**Status carry-over**
- 7TV: `publicListed` → public listing approved; not listed (public or private) → listing pending; `approvedPersonal` → personal use approved, `deniedPersonal` → denied ("Denied for personal use on 7TV."), neither → pending. `private` → offered, ticked like the rest (amended 2026/11/30), imported private. `deleted`, `imagesPending` or no usable image → not offered. `nsfw` → listing pending, never carried. `defaultZeroWidth` → zero-width.
- BTTV: listing pending: nobody reviews a channel emote there before it shows, so there is no approval to carry over. FFZ: `public && status == 1` → listing approved; `public = false` → private (listing pending), ticked like the rest and imported private; `status != 1` → listing pending; `hidden` → not offered. Personal use is always pending for both (they have no such decision).
- FFZ modifiers: a modifier with no effect flags lays itself over the emote before it, so it comes in zero-width; one with effect flags (flip, rainbow, ...) has no match here and comes in plain, with a note. The flag meanings weren't verified against FFZ; this is the conservative reading.
- A carried approval has no reviewer and counts as done for karma (`karma_counted`), so a reviewer approving it earns nothing. Since ADR 0041 amendment 3 (2026/12/02) every imported emote gives its owner a flat +1 upload standing instead (no streak step, nothing while the rating is paused), and a migration paid out past imports once. An emote whose listing is pending goes through normal review, and its verdict moves karma as for any upload.

**Pictures**
- The best original is downloaded from the provider's CDN only (`cdn.7tv.app`, `cdn.betterttv.net`, `cdn.frankerfacez.com`): 7TV scale 4 (animated WebP, else GIF, for animations; PNG for still ones), BTTV `3x` as uploaded (no extension; amended 2026/11/30), FFZ the animated WebP at the biggest scale it has (`animated["4"]`, else `"2"`, else `"1"`; amended 2026/11/30, FFZ only makes the scales an upload was big enough for) else `urls["4"]`; an animated FFZ emote's preview is its animated scale 2. The download is capped at the upload cap (8 MB) and the timeout, then runs through the same checks as an upload: full decode under the emote rules (`upload::check_file`), the block list, and the refusal of a picture that is someone else's emote already (skipped with that reason; one that only looks alike comes in, since nobody is there to ask). The original is stored and the transcode queued. No database connection is held while a picture is fetched or stored.

**Jobs**
- `startImport` checks the account may upload (not held, holds `emotes.upload`), looks up ownership, makes a job (`emote_imports`) and runs it in the background on the api; `importJob` reads its progress from `emote_import_items` (one row per emote: imported, skipped or failed, with a plain reason). One running import per account (a partial unique index, `import_running`), at most 1000 emotes (`too_many`), two running at once per api instance. A job that hasn't moved for 10 minutes (the api restarted) reads as failed and frees the slot; starting again skips what came in. Each emote reads the account again: once it is restricted from uploading, blocked or deleted, the import stops and says so. The account gets `emote.import_finished` with the counts.
- Imports don't count against the pending-upload cap or the hourly upload limit (`emotes.imported_from` is set, and those counts leave such emotes out).
- No duplicates: `imported_emotes (provider, external_id)` is the primary key. A second import skips them ("Already imported."), and the preview marks them. Deleting the imported emote here lets it come again, with both approvals pending whatever the provider says: a verdict staff gave or took back here is never undone by importing anew. The preview says so. A picture staff rejected or took down from the same account before starts pending too.
- The worker makes the pictures in turns: an account's next one stands behind its own that wait and level with the first of everyone else's (`jobs::enqueue_turn`), so an import of 1,000 holds up nobody's upload. Profile pictures and cosmetics go before emotes, and everything that isn't a picture before those.
- Every imported emote is audited as `emote.imported` (actor and subject the account; `provider`, `external_id`, name and the statuses given).

**Personal use, for every emote**
- An emote enters the personal review queue only once it is in at least 5 channels' sets (`emotes::PERSONAL_REVIEW_MIN_CHANNELS`, the stored channel count, ADR 0039's `PERSONAL` tab and `counts.personal`). One constant, so it can be raised later.
- Personal emotes can't be wider than 3:1. An emote wider than that whose personal use is pending is denied at once with the reason "Personal emotes can't be wider than 3:1.": at upload (audited `emote.approvals_changed`, `"via": "shape"`), at import (also over a provider's approval: our rule wins, and the preview says so), and for existing pending emotes by the migration. The listing isn't touched.
- The guidelines page says personal emotes are approved much more strictly, similar to how Twitch approves sub emotes, with both rules.

**The model**
- Migration `20270102000101_emote_import.sql`: `emotes.imported_from`, `account_prefs.import_prompt_seen`, tables `emote_imports`, `emote_import_items`, `imported_emotes`, and the one-off 3:1 denial. Queries in `crates/db/src/imports.rs`; providers in `apps/api/src/import/providers.rs` behind a `Fetch` trait (`HttpFetch` in production, `StaticFetch` in tests, with no network).
- Erasing an account deletes its `emote_imports` (with their items) and `imported_emotes` rows (`privacy::erase`, listed in `every_reference_to_an_account_is_handled_by_erase`).

**API (additive)**
- `importSources: [ImportSource!]!` (`provider`, `name`, `available`, `reason` `NO_ACCOUNT` / `NOT_LINKED` / `PROVIDER_UNAVAILABLE`, `message`, `importable`, `alreadyImported`, `note`, `runningJobId`).
- `importPreview(provider: ImportProvider!): ImportPreview!` (`emotes: [ImportPreviewEmote!]!` with `externalId`, `name`, `tags`, `animated`, `width`, `height`, `originListing`, `originPersonal`, `publicListing`, `personalUse`, `personalReason`, `private`, `zeroWidth`, `notes`, `previewUrl`, `alreadyImported`, `emoteId`, `checked`; `note`; `maxPerImport`).
- `startImport(input: { provider, externalIds })` and `importJob(id): ImportJob!` (`state` `RUNNING` / `DONE` / `FAILED`, `total`, `done`, `imported`, `skipped`, `failed`, `error`, `items`).
- `Me.importPromptSeen` and `dismissImportPrompt: Boolean!`, so the website shows its sign-up prompt once.
- Error codes `import_no_account` (404), `import_not_linked` (409), `import_unavailable` (503), `import_running` (409). Notification kind `emote.import_finished`.

## Consequences
- New accounts can bring a library in one step, with the decisions 7TV and FFZ already made kept where they map; nothing is listed here that wasn't reviewed and public there.
- The personal queue gets smaller: emotes nobody uses wait outside it, and wide ones never reach it. A reviewer can still approve personal use in the edit dialog or with Approve both on a pending upload; the 5-channel rule is about the queue.
- BTTV imports miss emotes only shared elsewhere until BTTV offers a way to list them.
- An import that dies with the api is resumed by starting it again, not automatically.
- Tests: `apps/api/tests/import_flow.rs` (ownership, statuses per provider, private, deleted and NSFW, 3:1 at upload and import, the 5-channel rule, duplicates, one running import, audit, notification, the prompt, erasure), unit tests in `import/providers.rs`, the query tests in `crates/db/tests/queries.rs`, the contract and mock conformance entries, and `apps/web/dev/mock-imports.test.mjs`.

## Amendment 2026/11/30

- The 3:1 rule holds everywhere, not only at upload and import: no code path sets personal use to approved for an emote wider than 3:1. `reviewApprovals` (Approve both, the personal queue, the edit dialog with `onlyPending: false`) refuses personal use alone for such an emote with `personal_too_wide` (422; in a batch the emote is listed in `failed`, the others go through); with the listing decided in the same call, the listing goes through and personal use is denied with "Personal emotes can't be wider than 3:1." (audit and notice carry it as `personal_reason`). `approveEmote`, `reviewEmotes` and `setEmoteFlags` never touch personal use. The website disables those approvals with the reason, the dev mock does the same. The 5-channel rule stays a queue-entry rule: staff may still approve earlier.

## Amendment 2026/11/30 (2)

- Private emotes (7TV `private`, FFZ `public = false`) are ticked by default like every other emote that can come, so Import all takes them and the counts the website shows (Import all (N), N come in, Start import (N)) agree. They still come in private, and zero-width ones keep that flag. `startImport` without IDs takes them too.
- FFZ animated emotes: the moving picture wins over the still one at any scale (`animated["4"]`, `"2"`, `"1"`), and the preview of an animated FFZ emote moves too.
- Sources, best first, each one falling back to the next when it can't be downloaded or read (the first problem is the one reported). None of the three keeps the upload itself for us:
  - 7TV v4 `images` lists only its own encodes (scales 1 to 4; GIF, WebP and AVIF for animations, `_static` PNG, WebP and AVIF first frames; no original field). Animated: 4x WebP (8-bit alpha), 4x GIF (1-bit alpha, jagged edges), then the same at 3x. Still: 4x PNG (lossless), 4x WebP, then 3x. AVIF is never picked (not read here).
  - BTTV: `3x` with no extension is the upload in its own type; `3x.<type>` (BTTV's re-encode) is the fallback.
  - FFZ: `animated["4"]`, `"2"`, `"1"`, then the still `urls`.
- Emote files keep soft alpha edges (all uploads, not only imports): frames are resized with premultiplied alpha (straight-RGBA resizing mixed the black of see-through pixels into the rim: dark, ragged outlines), and lossy WebP uses libwebp's drawing tuning, sharp RGB to YUV and a lossless alpha plane.

## Amendment 2026/12/05: the prompt is asked once per account, at sign-up

Owner rule: the import prompt shows only on an account's first sign-in ever and only when there is something to import, never again on another device or after cookies were cleared. The state was already kept on the account (`account_prefs.import_prompt_seen`), but three paths left it open: an account with nothing to import stayed unsettled (so emotes uploaded elsewhere later brought the prompt up on some later sign-in), the prompt was settled when it closed rather than when it opened, and accounts made before the import existed had never been settled.

- The website settles it (`dismissImportPrompt`) as the dialog opens, and also without showing it when no platform has anything to import and none was unreachable.
- `Me.importPromptSeen` is also true for any account older than 24 hours (`imports::PROMPT_WINDOW_HOURS`), whatever the stored flag says. No migration: older accounts are covered by the rule.

## Amendment 2026/12/28: nobody is looked up before a yes

`importSources` sends an account's Twitch and Kick user IDs to 7TV and its Twitch user ID to BTTV and FFZ. So the website runs it only after the person pressed "Look for my emotes", never by itself.

- The sign-up prompt says which user ID goes to which platform and offers "Look for my emotes" and "Not now". It can't know whether there is anything to import, so it shows once to every account on its first day; this replaces "only when there is something to import" in the amendment of 2026/12/05. The rest of that rule stays: settled as it opens, never again on another device. An account without Twitch and Kick isn't asked.
- The import dialog, opened from "Import from other platforms", asks the same before its first lookup. A yes counts until the page loads again.
- "Import from other platforms" is always on your own uploads. That page looks nothing up; why a platform can't be used is said in the dialog.
