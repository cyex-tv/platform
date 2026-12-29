# 0048: Active sets across accounts

- Status: accepted (owner request, 2026/12/02)
- Date: 2026/12/02
- Builds on: 0010 (roles and permissions), 0014 (account editors), 0017 (set visibility), 0019 (account deletion)

## Context
The owner asked for a pop-up on a profile where the channel owner, the account editors who may pick its active set, and staff with the right permission see every emote set of every account they manage, grouped by account, and can make any of them the channel's active set. A channel may then show a set another account owns.

Until now `updateChannelSettings` refused any set but one of the channel owner's channel sets (`invalid_active_set`). Picking the active set was for the owner and their account editors with `sets` or `channels` (0014, amendment 2026/11/22), and an editor only for sets their grant covers.

## Decision

### Who may pick a channel's active set
Channel C, owned by account O:
- O;
- an account editor of O with `sets` or `channels` (unchanged);
- **new:** staff holding `channels.manage_any`. They reach the accounts `editors.manage_any` reaches: never the owners' (`owner_protected`) and only accounts below their highest role (`not_below_you`). App sessions never hold staff permissions (0021). Only the active set: the other channel settings still need `channels`. Their change is audited with `"via": "channels.manage_any"`, which the owner's public activity feed leaves out, as other staff actions, and the owner is told (`channel.active_set_changed`).

`channels.manage_any` is new. The built-in Admin role, which starts with every permission, gets it (migration `channels_manage_any`); no other role changes.

### Which set may be picked
Only `CHANNEL` sets (personal, global and event sets never). A set S owned by account A:
- **A is O:** as before. The owner picks any; an editor needs a grant covering S (`forbidden` otherwise); staff pick any of O's channel sets they may open (a `PRIVATE` one needs `sets.edit_any` as well, otherwise `not_found`, 0017).
- **A is another account:** the caller must manage A's sets: the caller is A, or an account editor of A with `sets` whose grant covers S. An editor of A with `sets` whose grant doesn't cover S gets `forbidden`; anyone else `invalid_active_set`. Staff who pick through `channels.manage_any` choose among O's sets only: no third account's, and none of their own, which they could change at will afterwards.
- A `PRIVATE` set, one staff hid (0017), is `forbidden` whoever owns it, except to staff who see private sets.

Accounts are one per person, so "a set of another account I own" is the caller's own account: an editor of O may put one of their own channel sets on O's channel.

### `channelActivatableSets(platform, id)`
Signed-in only. The sets the caller may pick for the channel, grouped by owner as `ActivatableSetGroup { account, sets }`: the channel owner's group first, then the caller's own (when they are not the owner), then the accounts they edit with `sets` (not O, not themselves) by display name, ignoring case. Staff who pick through `channels.manage_any` get the channel owner's group only. Sets oldest first, limited by each grant's sets, without preview emotes; groups without sets and accounts that are gone are left out. Empty when the caller may not pick the channel's active set (and for staff refused as above). At most 50 edited accounts and 200 sets per group. `SetSummary.active` keeps its meaning ("a channel shows this set"); the active set of this channel is `channel.activeSetId`. Private sets are left out, except for staff who see them. Apps need the scope `channels.active_set` (0090).

### What changes with a foreign active set
Checked and, where needed, fixed:
- **Serving it** (`GET /v1/channels/{platform}/{id}`, `GET /v1/sets/{id}`, `POST /v1/sets/lookup`): the channel names its set by ID and the set is read by ID, with no owner check. A `PRIVATE` set shown by any channel is open to everyone (0017), whoever owns it. Unchanged.
- **Events and the read cache:** `channel.active_set_changed` goes to the channel's topic as before. A set's changes go to every channel showing it (`channels::using_set`, by `active_set_id`), so changes by A reach O's channel. The read cache drops entries by event topics and set ID. Unchanged.
- **Hiding and erasing the owner of the set (0019), fixed:** an account whose deletion is pending hides its sets, and erasing it deletes them (the channel's link is cleared by the foreign key). Before, only the account's own channels heard of it. Now every other channel showing one of its sets gets `channel.active_set_changed` too: null when hidden or erased, the set again when restored.
- **Channel counts and popularity** count channels by `active_set_id` and the channel's own account; nothing assumes the set's owner. Unchanged.
- **`channelEditableSets`:** it listed only the channel owner's sets, so `canEditActiveSet` was false for a foreign active set the caller may change. It now also checks the channel's active set when another account owns it, and lists it when the caller may change it. `role` still comes from the channel owner's sets only.
- **Profile `activeSets`:** lists the set each channel shows; a foreign one is named only when anyone may open it (not one of an account whose deletion is pending).
- **Activity feed:** "changed the active set" named only the owner's own listed sets and dropped the line otherwise. It now names any listed set (not of an account whose deletion is pending).
- **Deleting a set:** `set_in_use` while any channel shows it, unchanged. A's set shown on O's channel can't be deleted by A until O, O's editors or staff pick another. Accepted for now; a later change may let A take their set off other channels.

### API
Additive only: the permission `channels.manage_any`, the query `channelActivatableSets`, the type `ActivatableSetGroup`. `updateChannelSettings` accepts more than before and refuses nothing it accepted; `invalid_active_set` keeps its code with a wider meaning. Descriptions of `UpdateChannelSettingsInput.activeSetId`, `ChannelEditableSets.sets` and the error code are updated. Migration `20270107000201_channels_manage_any.sql`.
