# 0120: Extra personal sets

Date: 2027/01/01. Status: accepted (owner's request). Changes 0038: an account can have more than one personal set.

## Decision

- Every account keeps its **one personal set** from sign-up: same name for everyone, not deletable. Nobody without a permission sees or has a choice of type when making a set.
- Staff with **`sets.personal`** (part of `sets.edit_any`; the migration gives it to every role that names that one) make **extra** ones (`emote_sets.is_extra`, `EmoteSet.isExtra`), for themselves and for accounts below their highest role that aren't an owner's, blocked or deleted. At most 10 per account. `createSet(kind: PERSONAL)` makes them; without the permission it answers `personal_set_exists`, as before.
- An extra set has a name, and its owner renames and deletes it like a channel set. It has the slots of a personal set (the owner's roles, or a staff override) and takes only emotes approved for personal use.
- **Chat clients need no change.** `personalSet`, `personalSets`, `personalSetId` and `sets` in the lookups stay the one main set. Extra sets come where event sets do (0044): in `eventHolders` / `event_holders`, before the event sets, and in `eventSets` / `event_sets`. A channel that turned personal emotes off hides them too. Changes send `personal.updated` to the owner's `user:` topics, deleting one as well.

## Alternatives

Merging the extra sets' emotes into the one answered set was rejected: its version, capacity and delta reads would no longer describe one set.
