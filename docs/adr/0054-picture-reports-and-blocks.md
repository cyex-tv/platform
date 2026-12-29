# 0054: Reporting profile pictures, and blocking removed ones

- Status: accepted
- Date: 2026/12/04

## Context
ADR 0051 left two things open: reports only supported emotes, and a picture staff removed could be uploaded again at once. The owner decided both on 2026/12/04.

## Decision

### Reporting a picture
- A signed-in user reports another account's **custom** picture (the one everyone sees now: set, ready, the account a subscriber now and not blocked, the rule the chat lookup uses). The platform picture can't be reported. Entry: the profile header's More menu, "Report profile picture", only on an account that shows a custom picture, never your own (`own_account`). It opens the same report form as emotes, with the same text field and rules (1 to 500 characters).
- It is the same machinery, not a second system. The `reports` table gains `kind` (`emote` or `avatar`), `avatar_id` (the `account_avatars` row, `ON DELETE SET NULL`) and `avatar_sha256`; `emote_id` becomes nullable and a check keeps each kind consistent. So the permission (`reports.file`), the hourly cap (10, emote and picture reports together), the ban from filing (`tickets_blocked`), one open report per reporter and target (`already_reported`), the queue, `dismissReports` and the audit rows are the ones emote reports have. `reportPicture(accountId, reason)` is the one new mutation.
- **The report points at one picture**, the row that shows at that moment, not at the account. If the account switches pictures later the report still names the picture that was reported, and staff see whether it is still the current one. The hash is kept on the report as well. No account is named on the report: the uploader is whoever the row belongs to, so erasing an account leaves only the hash.
- **When the picture is gone** the open reports on it close with it: deleted by its owner, pushed out of the history by a newer upload, or erased with the account: dismissed with "The picture was deleted."; removed by staff: actioned. A report can't stay open on a picture that no longer exists. Resolving one anyway answers `picture_gone`.
- **Staff** see picture reports in the existing queue (`reportQueue`, `emotes.review`, `emotes.takedown` or `reports.manage`), marked as picture reports, with the picture, the uploader and whether it is still their current picture. Actions: dismiss; remove the picture (`resolveReport` with `REMOVE_PICTURE`, needs `avatars.remove`, and the same guards as ADR 0051: not the owner, not yourself, not an account at or above your highest role); stop uploads (the existing `restrictAvatarUploads`, from the same panel). `TAKE_DOWN`, `REJECT_EMOTE` and `DELETE_EMOTE` on a picture report and `REMOVE_PICTURE` on an emote report answer `bad_report_action`. The account page's report list (`accountReports`) includes picture reports about the account. Removing is as in ADR 0051 (content removal for every holder, owners notified, files deleted at once) and also closes the open reports on every removed copy. When the removal has no note, the owner is told "Removed after a report." and never the reporter's words.

### Blocking a removed picture
- When **staff** remove a picture (the remove button, a report's Remove picture, or "also remove the current picture" with a restriction) its SHA-256, the hash the upload path already computes, goes on a block list (`avatar_blocked_hashes`). An upload of the same bytes by anyone is refused with `avatar_blocked`: "That picture was removed by staff and can't be uploaded again." The check runs under the hash's advisory lock, the one a removal takes, so a block placed while a file is checked counts. A user deleting their own picture never blocks it.
- The list holds only the hash, when, and which moderator. No reason, no uploader, no account: erasing an account leaves nothing of it here (a moderator's own id is set to null when their account is erased). The reason stays in the audit log (`avatar.removed`, with `blocked`) as before.
- **Lifting:** `avatars.remove` (no new permission) lists the blocked hashes (`blockedPictures`, newest 100 and the total) and lifts one (`liftPictureBlock`, audited `avatar.block_lifted`). The list sits on the admin account page's Moderation tab under the profile picture box, as a short table: the hash start, when, who, Lift.
- A holder ranked too high to be acted on (ADR 0051) keeps its picture when staff remove the content; the hash is blocked anyway, so nobody can upload it again, including that holder if they remove and re-add it.
- Exact bytes only: a re-encoded or cropped copy is a different file and passes. Matching by look (as the emote blocklist's dHash does) is not done for pictures and would be its own decision. The file of an emote that was taken down is refused as a profile picture too (`blocked`), by its bytes in the same way.

## Consequences
- A staff removal now also changes a shared list, so lifting is the way back for a mistaken removal.
- Reports and the queue count both kinds; the Reports section of the admin site groups picture reports per picture, not per emote.
- Not built: notifying the reporter of the outcome (emote reports don't either), and reporting a platform picture.

## Amendment (2026/12/28): emote reports
- An emote report lists the other accounts' emotes made from the same file (`Report.sameFile`), since `TAKE_DOWN` takes them along. The answer of `takedownEmote` lists them too.
- Two more ways to end one, for an emote whose name is the problem: `REJECT_EMOTE` rejects the reported emote while it waits for review (`emotes.review`), `DELETE_EMOTE` deletes it (`emotes.delete_any`). Both leave the file and the other emotes alone, and act and tell the owner as the same action elsewhere does.
- A takedown from a report without a note tells the owners "Taken down after a report.", never the reporter's words, as for pictures.
- The emote block list has its own permissions to see and to lift (ADR 0010, amendment 2026/12/28). `docs/takedown.md` says what goes on it.

## Amendment (2026/12/29): what the reviewer saw

`resolveReport` takes `seenName` and `seenTags`, as `rejectEmote` does: `REJECT_EMOTE` is refused (`not_pending`) when the emote's name or tags changed since. The website's reports page sends both.
