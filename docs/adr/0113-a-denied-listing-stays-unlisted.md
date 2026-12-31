# 0113: A denied listing stays unlisted, and reviewers can delete

- Status: proposed
- Date: 2026/12/31
- Amends: 0024 (moderation), 0039 (approvals), 0041 (upload standing), 0092 (unlisted emotes are open)

## Context

The review queue had two ways to say no. "Deny public listing" kept an emote unlisted and open (ADR 0092). "Reject" closed it for everyone but its uploader. Reject was the main button, so uploads that only shouldn't be in search were closed. The owner: "there is no complete deny, there is only approved or denied from public listing".

## Decision

**Rejecting denies the listing.** `rejectEmote`, the verdict `REJECT` and the report action `REJECT_EMOTE` make a waiting emote an approved, unlisted one: open by link and from the uploader's profile, anyone may add it, never in search. Personal use stays undecided and waits in its own queue. The uploader gets `emote.approved` with `public_listing: denied` and the reason. Nothing sends `emote.rejected` any more.

**Deleting is for what breaks the rules.** `reviewEmotes` takes the verdict `DELETE`. It needs a review permission and `emotes.delete_any`, reaches only accounts below the reviewer, only emotes that still wait in one of the two queues, and only as the reviewer saw them (name and tags). It is the same deletion as on the emote's page: out of every set, restorable by staff for 7 days, the uploader is told with the reason.

**Standing is unchanged** (owner): a denied listing costs what it did, a deletion costs the points of a removed emote.

**Emotes rejected before become unlisted** (owner), by a migration. One whose picture is on the blocklist stays closed, and so do taken-down ones.

## Consequences

- The state `rejected` stays in the schema for the few that remain closed; nothing new enters it.
- A deleted emote's file can be uploaded again. Taking an emote down still blocks its file.
