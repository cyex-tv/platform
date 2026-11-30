# 0041: Uploader karma and instant approval

- Status: accepted (owner decisions of 2026/11/29)
- Date: 2026/11/29
- Builds on: 0039 (two approvals per emote), 0024 (moderator flags), 0010 (permissions)

## Context
Every upload waits in the review queue until a reviewer decides its public listing (ADR 0039). Uploaders whose uploads are approved again and again cost reviewers time for nothing. The owner wants a reputation per account: points earned by approved uploads and lost by bad ones, and at a threshold the account's uploads skip the wait.

## Decision

**The rules (owner)**
- Each account has **points** and a **streak**. When a reviewer approves the public listing of one of its uploads: the streak goes up by one, then points go up by 1 if the new streak is 1 to 10, by 2 if 11 to 20, by 3 from 21 on.
- Public listing **denied**, or the emote **unlisted** by a moderator: points -4, streak 0. A rejection (`rejectEmote`, which denies both approvals) counts as a denied listing.
- Emote **deleted or taken down by staff**: points -10, streak 0. Not when the uploader deletes it, nor one of their account editors (with Manage, ADR 0014), also when that editor is staff. A takedown counts once per emote (it takes every upload of the same image, and each owner loses 10); deleting an emote that is already rejected or taken down costs nothing more.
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
