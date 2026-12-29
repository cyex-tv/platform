# 0041: Uploader karma and instant approval

- Status: accepted (owner decisions of 2026/11/29; amended 2026/11/30)
- Date: 2026/11/29
- Builds on: 0039 (two approvals per emote), 0024 (moderator flags), 0010 (permissions)

## Context
Every upload waits in the review queue until a reviewer decides its public listing (ADR 0039). Uploaders whose uploads are approved again and again cost reviewers time for nothing. The owner wants a reputation per account: points earned by approved uploads and lost by bad ones, and at a threshold the account's uploads skip the wait.

## Decision

**The rules (owner)**
- Each account has **points** and a **streak**. When a reviewer approves the public listing of one of its uploads: the streak goes up by one, then points go up by 1 if the new streak is 1 to 10, by 2 if 11 to 20, by 3 from 21 on.
- Public listing **denied**, or the emote **unlisted** by a moderator: points -4, streak 0. A rejection (`rejectEmote`, which denies both approvals) counts as a denied listing.
- Emote **deleted or taken down by staff**: points -10, streak 0. Not when the uploader deletes it, nor one of their account editors (with Manage, ADR 0014), also when that editor is staff. A takedown counts once per emote, for at most 25 emotes of one owner (it takes every upload of the same image, and each owner loses 10). It reaches deleted emotes too: an owner with only deleted ones loses 10 for one of them, and nothing when staff had deleted it, which cost them then. Deleting an emote that is already rejected or taken down costs nothing more.
- **Decay**: -10 points for every full 30 days since the account's last reviewer-approved upload. Never written by a job: see the model.
- **Floor** -50. **Threshold** 100: at or above 100 (decay included) the account has **instant approval**; below it, it doesn't.
- **Anti-abuse**: automatically approved uploads earn nothing (nobody reviewed them), but a later denial, unlisting, deletion or takedown of them costs as above. Staff can see and reset an account's karma.

**What we decided on top**
- **Once per emote.** An emote's public listing earns at most once (`emotes.karma_counted`), so a rename that sends an approved emote back to review (ADR 0039), or a reviewer flipping a listing back and forth, doesn't farm points. Emotes approved before this change count as done. Penalties have no such gate beyond "only when the listing changes to denied" (unlisting an unlisted emote again changes nothing).
- **Nobody rates themselves.** A reviewer approving their own upload earns nothing, and staff unlisting or deleting their own emote lose nothing.
- **Which actions count.** Listing verdicts from every path move karma the same way: `approveEmote`, `reviewEmotes`, `rejectEmote`, `reviewApprovals` (queues and the edit dialog), `setEmoteFlags` and `updateEmote` by staff (`PUBLIC` approves, `UNLISTED` denies, ADR 0039). Personal-use verdicts don't move karma: the owner's rules are about the public listing. Merges (ADR 0040) don't either: a merge is staff tidying duplicates, not a removal for cause.
- **Instant approval on upload.** When the owner of a new upload (the account it is uploaded to, also when an editor uploads for them) has 100 or more, the same transaction approves its public listing (`state` approved, listed unless private), with `reviewed_by` empty. **Personal use stays pending** and is decided in the personal queue as for any approved emote: the owner's rule names the public listing only, and a personal emote shows in every channel its owner chats in, so it keeps its own review. The audit log gets `emote.approved` with no actor and `after` holding `"via": "karma"` and `"automatic": true` (so it shows on the owner's activity feed as an upload, as a reviewer's approval does), and the owner gets the `emote.approved` notification with `"automatic": true`. The emote is marked counted, so it never earns.
- **Who sees and resets it.** The account itself (`myKarma`, `accountKarma` on its own ID). Staff with `users.view`, `users.restrict` or `users.restrict_uploads` read anyone's (`accountKarma`); `users.restrict` or `users.restrict_uploads` reset it (`resetAccountKarma`): 0 points, no streak, no approval date. Audited as `account.karma_reset` with the points, streak and last approval before and after. No new permission: karma is about trusting an account's uploads, which those permissions already cover. (Superseded 2026/11/30, ADR 0010: reading is `users.karma`, resetting `users.karma_reset`.)

**The model**
- Migration `20270101000101_uploader_karma.sql`: table `uploader_karma` (`account_id`, `points` CHECK >= -50, `streak`, `last_approved_at`, `decayed_periods`, `updated_at`), no row meaning 0 and no streak; column `emotes.karma_counted`.
- `points` is the value at the last write. Current points = `points - 10 * (full 30-day periods since last_approved_at - decayed_periods)`, never below -50. Every write (approval, penalty) first folds the decay in (`decayed_periods` set to the periods so far), so it is taken once; an approval then resets `last_approved_at` and `decayed_periods`. Rules and arithmetic live in `apps/api/src/karma.rs` (unit-tested), queries in `crates/db/src/karma.rs`. Writes lock the account's row, in the transaction of the verdict.

**API (additive)**
- `myKarma: UploaderKarma!` and `accountKarma(accountId): UploaderKarma!`; mutation `resetAccountKarma(accountId): UploaderKarma!`.
- `UploaderKarma { points streak nextApprovalAdds threshold floor instantApproval lastApprovedAt nextDecayAt }`. `nextDecayAt` is null with no approval yet, or at the floor.

**Website**
- The owner's Overview tab shows an "Upload standing" tile: points, streak and what the next approval adds, how far to 100 with a bar, whether uploads are approved instantly, and one line on what lowers it (unlisted -4, removed -10, -10 per 30 days without an approved upload). Only the owner sees Overview.
- Staff see the same tile on the admin account page, with Reset for those who may.

## Consequences
- Nothing changes for anyone until they earn 100: an account needs at least 44 approvals in a row to get there (10 + 20 + 24 x 3 = 102; more with denials in between), and it must keep uploading approved emotes to stay.
- An account with instant approval can publish an image nobody looked at. Reports and takedowns still work, and each costs it 10, so a bad upload takes the status away quickly.
- Existing accounts start at 0: earlier approvals aren't replayed.
- Tests: `apps/api/tests/karma_flow.rs` (steps, -4, -10, own and editor deletes, decay, floor, threshold, automatic approvals earn nothing, staff read and reset) and the unit tests in `apps/api/src/karma.rs`.

## Amendment 1 (2026/11/29): history and the Upload standing tab
The owner asked for a breakdown of an account's standing with a graph, so its karma needs a past, not only the row of its last write.

**The log.** Migration `20270101000201_uploader_karma_events.sql`: table `uploader_karma_events` (`account_id`, `at`, `kind` one of `approved`, `denied`, `removed`, `reset`, `decay`, `delta`, `points_after`, `streak_after`, `emote_id` nullable, `actor` nullable). Every write of `uploader_karma` (a reviewer approval, a denial or unlisting, a removal, a staff reset) appends its rows in the same transaction (`karma::change_events`, unit-tested). `delta` is what the change did after the floor, so `points_after - delta` is always the points before it. Instant approvals still write nothing: they move no karma. Earlier changes aren't replayed: history starts with this migration.

**Decay stays lazy (decided).** Nothing is written by a job. A write that folds decay in first appends one `decay` row per 30-day period it takes off, dated at the end of that period (`last_approved_at + 30 × n` days), then the change itself; so the stored rows are in time order and every period appears once. Periods not folded yet are added by the reader (`derived: true`) and never stored; the next write stores the same rows with the same dates. Decay stops at the floor (a period that takes nothing off writes nothing).

**Privacy.** Erasing an account deletes its rows and clears it as `actor` on others' (`privacy::erase_account`, listed in `every_reference_to_an_account_is_handled_by_erase`). A deleted emote keeps its name in the history but loses its link. The API never shows `actor`: the account sees what happened, not which staff member did it.

**API (additive).** `myKarmaHistory(first): KarmaHistory!` and `accountKarmaHistory(accountId, first): KarmaHistory!` next to `myKarma` and `accountKarma`, with the same readers. They are root fields rather than a field on `UploaderKarma` because that type lives in the shared crate, which has no database. `first` is 1 to 200, default 50. `KarmaHistory { events series }`: `events` newest first (`KarmaEvent { at kind delta pointsAfter streakAfter emoteId emoteName derived }`), `series` oldest first (`KarmaPoint { at points }`: the points before the oldest change listed, after each, and now), drawn as steps.

**Website.** The profile has an **Upload standing** tab (`?s=standing`, after Uploaded emotes) for the owner and for staff who may read karma: a step chart of the points with the 100 line, the current points, streak and next gain, the distance to instant approval, the rules, and the recent changes with links to the emotes. The Overview tile shrinks to a summary (points of 100, a bar, the streak) with a link to the tab. The staff account page keeps its tile with Reset.

## Amendment 2 (2026/11/30): decay from uploads, -3, no ceiling, keep unlisted, the staff flag, public ratings
Owner decisions of 2026/11/30. Migration `20270103000501_karma_rules_v2.sql`.

**Decay runs from the last upload.** The -10 is for every full 30 days without an upload: any upload to the account counts (approved or not, kept unlisted too, also one an editor makes for it) and so does each imported emote (ADR 0043). A long review queue never costs points. Column `uploader_karma.decay_from` is the clock: every upload folds the decay due so far in (writing its `decay` rows, as any write does), then sets `decay_from` to now and `decayed_periods` to 0 (`karma::upload_made`, in the upload's transaction). An approval no longer restarts the clock; it still sets `last_approved_at`. The migration first folds in the decay due under the old rule (from `last_approved_at`), writing the same `decay` rows a write would, then moves the clock to the later of the last approval and the last upload or import, with the periods since then counted as taken: nobody is charged twice and nothing is given back. The fold already uses the new floor for decay (below).

**Denied or unlisted: -3** (was -4). Removed by staff stays -10. Rows written before keep their -4.

**No ceiling.** Points go on above 100 (there never was a cap in code; the floor stays -50). The threshold stays 100, so an account well above it can absorb an unlisting.

**Keep unlisted.** An upload whose owner has instant approval (points at 100, or the staff flag below) may send `keep_unlisted=true` on `POST /v1/emotes`; anyone else gets `403 keep_unlisted_not_allowed`. The emote is usable at once (`state` approved), its listing stays `pending` with the new column `emotes.listing_requested = false` (default `true`; every existing emote asked for one), so it is unlisted (the trigger of ADR 0039), not in the public-listing queue (which reads `state`), and personal use is reviewed as usual. Audited as `emote.approved` by nobody with `"via": "keep_unlisted"`; no notification (the owner chose it). No listing verdict on such an emote moves karma: a staff approval, denial or unlisting (`karma::counts`). A deletion or takedown by staff still costs -10, as for any emote: keeping an emote unlisted protects against listing decisions only. A rename doesn't send it to review (`emotes::resubmit` skips it), unless staff listed it meanwhile: then it goes back to review like any listed emote, and `listing_requested` becomes true. The owner, or an account editor with Manage, asks for the listing later with `requestEmoteListing(id)`: the emote goes back to `pending` and into the queue like a new upload (counted against the pending cap, never approved instantly) with normal karma; anything else is `409 listing_not_requestable`. Audited as `emote.listing_requested`. API (additive): `EmoteApprovals.listingRequested` (`approvals.listing_requested` in REST); the website shows the listing as "Not requested".

**The staff flag.** New permission `uploads.grant_instant` ("Grant instant approval"), given to the built-in Admin role by the migration. Columns `accounts.instant_approval_at` and `instant_approval_by` (cleared as `by` on erase, like `all_cosmetics_by`). `setInstantApproval(accountId, enabled)` turns it on or off (audited `account.instant_approval_granted` / `_removed`; the account gets the notification `account.instant_approval` with `enabled`); `accountInstantApproval(accountId)` reads it (`uploads.grant_instant` or `users.karma`). While it is on, the account's uploads are approved instantly whatever its points (audited `"via": "instant_approval"`), and its rating is **paused**: no karma change is applied (approvals, denials, removals and uploads write nothing), and no decay is worked out after the moment it was set. Turning it on first folds the decay due so far in. Turning it off moves `decay_from` on by the time paused, so the rating resumes where it stood and the paused days never count. A staff reset still works while paused. The flag and the reset are for accounts below the caller's highest role (`not_below_you`, ADR 0010). `UploaderKarma.paused` says so (and `instantApproval` is true, `nextDecayAt` null); the profile tab shows the standing greyed out under "Paused: instant approval granted by staff", and the admin account page has the toggle next to the standing.

**Ratings are public.** `accountKarma` and `accountKarmaHistory` need no sign-in and no permission. The history never shows who did what (as before), and to anyone but the account itself and staff who read karma (`users.karma`, ADR 0010 amendment 2026/11/30) it leaves emotes that are private or not approved (waiting, rejected, taken down) unnamed and unlinked. To them a deleted or blocked account has no rating (`not_found`). The Upload standing tab is on every profile; event labels are plain: "Emote approved", "Unlisted", "Removed", "Reset", "No uploads for 30 days". `uploadQuota.instantApproval` tells the upload form whether to offer the Keep unlisted tickbox (with a link to `/guidelines#listing`). The guidelines gained "What gets listed publicly" (`#listing`) and "Upload standing" (`#standing`).

**Tests.** Unit tests in `apps/api/src/karma.rs` (decay from uploads, approvals don't restart it, no ceiling, -3, pause and resume, private names in the public history); `apps/api/tests/karma_flow.rs` (the same through the router, keep unlisted and asking for the listing, the flag with its audit, notification and Admin grant, public reads).

**Owner answers (2026/11/30, later the same day).**
- A staff removal or takedown of a kept-unlisted emote still costs -10; keeping it unlisted only spares it listing denials and unlistings.
- Imports count as uploads for the decay clock (each imported emote starts it again, `karma::upload_made` in the import's transaction), but imported emotes never earn and never add to the streak: they are marked `karma_counted` on import whatever their carried listing state, so a reviewer approving a pending import later earns nothing. Penalties on them apply as usual.
- **Decay stops at 0** (`karma::DECAY_FLOOR`): inactivity alone never takes points below 0, and takes nothing from points already at or below 0. Denials and removals still go down to the -50 floor. `nextDecayAt` is null at or below 0.
- Auditing a kept-unlisted upload as `emote.approved` with `"via": "keep_unlisted"` stays, and asking for the listing later always goes to the queue (never instant).

## Amendment 3 (2026/12/02): imports earn a flat +1

Owner decision, replacing "imports never earn" (amendment 2, owner answers): every emote that comes in through an import (ADR 0043) gives its owner a flat **+1** upload standing.

- It counts once for each emote of the provider: one that was deleted here and is imported again adds nothing and only starts the decay clock again.
- The streak is not touched, and the +1 is not the streak step. A reviewer approving an imported emote later still earns nothing more (it stays `karma_counted`); penalties on it apply as usual.
- Nothing while the rating is paused (`accounts.instant_approval_at` set), as for every other change.
- The import's transaction calls `karma::import_made(owner, emote)`: it folds the decay in, restarts the decay clock as an upload does, adds `karma::IMPORTED` (1) and writes a history change of the new kind `imported` with the emote. API (additive): `KarmaEventKind.IMPORTED`; the website labels it "Imported".
- Past imports are paid out once by the migration `20270107000101_import_standing.sql`: +1 for every emote an account imported (every emote on record with `imported_from`), for accounts not paused, with one `imported` history row per account for the whole amount, dated at the migration, and the decay clock left alone.
- Tests: unit tests in `apps/api/src/karma.rs`; `apps/api/tests/import_flow.rs` checks the points, the streak and one `imported` event per emote.

## Amendment 4 (2026/12/28): points from imports don't count towards instant approval

Owner decision. Instant approval says that reviewers approved an account's uploads again and again. Nobody here reviewed an import, and a thousand emotes can come with one.

- The +1 of an import stays in the points and in the history. `uploader_karma.from_imports` keeps how many of the points came from imports, and the threshold is compared with the points without them (`karma::earned`; additive: `UploaderKarma.earnedPoints`).
- Both numbers go through the same rules (approvals, penalties, decay, the floor), so the earned points are what the account would have without its imports.
- The migration `20270321000104_karma_from_imports.sql` fills the column from the history since the last reset, up to the points the account still has. An account that got to the threshold with imports alone loses instant approval.
- Suggesting seasonal links (ADR 0063) still reads all the points.

## Amendment 5 (2026/12/29): imports earn nothing

Owner decision, replacing amendments 3 and 4. After amendment 4 the standing page said two things at once: 187 points, and an empty bar, because all 187 came from imports.

- An import adds no points and writes no history change. It still starts the decay clock again, as an upload does (`karma::upload_made`; amendment 2). A reviewer approving an imported emote later still earns nothing.
- There is one number again. The threshold and seasonal links (ADR 0063) read the points.
- The migration `20270331000101_standing_without_imports.sql` takes past imports out. It counts each history that has an import again from its start: the `imported` rows go, and decay and penalties take from the points that are left, with the same floors. The stored points become what that history ends at. Where they didn't match the history before, they lose `from_imports` instead.
- What was imported stays on record in `imported_emotes` and the audit log.
- API (additive): `UploaderKarma.earnedPoints` equals `points` and `StandingSettings.importedPoints` is always 0, both deprecated. `StandingSettingsInput.importedPoints` can be left out and is ignored. `KarmaEventKind.IMPORTED` is no longer sent.
- The columns `uploader_karma.from_imports` and `standing_settings.imported_points` stay at 0, so the release before this one still runs on the database.
