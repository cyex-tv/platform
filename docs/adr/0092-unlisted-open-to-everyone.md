# 0092: unlisted emotes are open to everyone but search

- Status: accepted (pending the owner's review)
- Date: 2026/12/23
- Amends: 0020 (visibility), 0039 (approvals)

## Context
Uploads start unlisted and wait for review, but until then only the uploader and staff could open them, and only the uploader's sets took them. An unlisted emote also didn't show on its uploader's profile. The owner: "unlisted emotes should be viewable by anyone if they get to the emote via the uploaders profile or a direct link. you can also add them to your set. unlisted simply means they cant be searched for or found through the regular emote search".

## Decision
- One rule for "open", `EmoteState::open(private)`: approved, or pending and not private. An open emote's page opens for anyone, it shows in every set that holds it, anyone may add it to a channel set, and its set events are published.
- **A private emote waiting for review stays hidden** from everyone but its owner, the owner's editors and reviewers, and only the owner's sets take it.
- Rejected, taken-down and deleted emotes stay closed. Rejecting an open emote tells the sets that hold it, so clients drop it.
- **The uploader's profile lists unlisted emotes**, those waiting for review included: `searchEmotes` with `owner` lets them in. Without `owner` nothing changes: search, browse, quick search, trending and activity feeds list approved, public emotes only.
- Personal, event and global sets don't take a pending emote. Site announcements, seasonal links and merge targets still need an approved one.

## Consequences
- An emote nobody has reviewed can show in someone else's chat until a moderator rejects it. Uploading keeps its limits, the image blocklist still applies, anyone can report a pending emote, and a rejection removes it everywhere at once.
- An approved emote that goes back to review after a rename no longer disappears from other people's sets meanwhile.
