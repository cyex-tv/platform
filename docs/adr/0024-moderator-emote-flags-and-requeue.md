# 0024: Moderator emote flags, and undone approvals go to the end of the queue

- Status: accepted
- Date: 2026/11/20
- Amends: 0010 (a new permission), 0020 (who changes visibility)

## Context
The owner's answers of 2026/11/20: moderators and above with the right permission can change an emote's flags after review, for example take a public emote off the listings so it is unlisted again. And the review queue's 5 second undo stays, but an upload whose approval was taken back goes to the end of the queue, not back to its old place.

## Decision
**Emote flags**
- Permission `emotes.flags` ("Edit emote flags" in the role editor's Emotes group; its tooltip says it covers the hidden flags too). Migration `20261210006002_emote_flags_permission.sql` gives it to the built-in Admin role; no other role changes. `emotes.edit_any`, which already changes everything about an emote, also covers it.
- `setEmoteFlags(id, input: { visibility, nsfw, zeroWidth })`: any field left out stays. Works on an emote in any state, not only during review, and never changes its name, tags or review state.
- Audited as `emote.flags_changed` (before and after: visibility, nsfw, zero_width; `via: emotes.flags`). A call that changes nothing writes nothing.
- When the visibility changes, the owner gets `emote.visibility_changed` (`{ emote_id, name, visibility, was }`), which can't be turned off, as a takedown can't. Not sent when staff change their own emote.
- Hidden flags: today the emote's flags that only staff see are its listing (visibility) and nothing else. A moderation-only flag added later goes in the same input and the same audit row.
- Website: an "Emote flags" panel for holders on the emote page, the review detail and the admin user page's uploads.

**Requeue on undo**
- An approval waits 5 seconds on the reviewer's page before it is sent (the API has no way to take one back), so the server never saw it. On Undo the page puts the card at the end of what it shows and calls `requeueEmotes(ids)` (needs `emotes.review`, up to 100, audited as `emote.requeued`, not-pending ones listed in `failed`).
- Migration `20261210006001_emotes_requeued_at.sql` adds `emotes.requeued_at`. The queue's upload-time order reads `coalesce(requeued_at, created_at)`, so for every reviewer the upload sorts after everything that was waiting. A verdict clears it.

## Consequences
- Newest-first (`descending`) shows a requeued upload first, as it is the latest to (re)enter the queue.
- The other sorts (uploader, name, review time) are unchanged.

## Amendment (2026/11/22)
NSFW is no emote flag any more (ADR 0020, amendment 2026/11/22): `setEmoteFlags` refuses `nsfw: true` (`nsfw_not_allowed`), and any save clears an old NSFW mark, which lets such an emote back on the listings. The audit rows keep their `nsfw` key (always `false` from now on). `emotes.flags` covers visibility and zero-width.

## Update 2026/12/26: Undo has its own place

The last verdict and its Undo no longer show as a toast, which lay over the next upload's Approve. They have a fixed spot in the bar at the foot of every queue view and of the inspector, so nothing covers or moves a button. The 5 seconds and the requeue stay as they are. A second press within 250 ms of a verdict is ignored: it is a double click, not a look at the next upload.

## Amendment (2026/12/28): the same notice for every staff change
Staff who change an emote's visibility with `updateEmote` (`emotes.edit_any`, `emotes.flags`) send its owner `emote.visibility_changed` too, as `setEmoteFlags` does. With either mutation, a call that changes nothing writes and announces nothing.

What staff set stays until staff change it: once they made an emote private or changed zero-width (`emotes.staff_private`, `emotes.staff_zero_width`), its owner and their account editors get `forbidden` for undoing that, and so do staff on an emote of their own. A reviewer's `PRIVATE` counts, too. Making it public again gives the choice back to the owner. Migration `20270322000110_emote_staff_flags_before.sql` notes the changes made before from the audit log. Staff change the flags of emotes of accounts below them only (ADR 0010).
