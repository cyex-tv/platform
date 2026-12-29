# 0090: App scopes for the active set and for asking about editors

- Status: accepted (pending the owner's review)
- Date: 2026/12/23
- Amends: 0021 (app sign-in), 0083 (developer apps)

## Context
A chat bot's author asked for a way to switch a channel's active set from their bot. The scope `sets.emotes` covers adding, renaming and removing emotes only. The website switches the set with `updateChannelSettings`, which also changes other channel settings, and an app's scopes are checked by mutation name.

The same bot wants to let a channel's cyex.tv editors use its `?add` command. It could see who the editors are but not whether they have the Emotes permission: `accountEditors` is closed to apps, and only the owner and editors with `EDITORS` may read it anyway.

## Decision
- A new scope `channels.active_set`: "Choose which set is active in channels you manage".
- It allows one new mutation, `setActiveSet(platform, id, setId)`. It does what `updateChannelSettings` does with `activeSetId` alone, through the same code: the same people may (the channel's owner, account editors with `SETS` or `CHANNELS`), the same sets, the same handling of shared sets and schedules. `setId` null clears it.
- `updateChannelSettings` stays closed to apps.
- The scope brings the query `channelActivatableSets`, so an app can offer the sets that can be picked, and like `sets.emotes` the other reads that list sets of accounts the person edits, `editorSets` and `channelEditableSets`. Apps without either scope don't get them: they show private sets too.
- cyex deck doesn't get the scope until it has a use for it.
- A new scope `editors.read`: "See what editors may do in channels you manage". It allows one new query, `channelEditAccess(platform, id, userId)`, which answers for one person at a time: their role, whether they may change the active set's emotes, and which sets they may change.
- It makes the same check `addSetEmote` would make for that person, leaving staff permissions out. A blocked or deleted account, or no account, gets no access.
- Only the channel's owner and editors who can change its emotes may ask, and the answer covers only sets the asker can change too. The full list with every permission (`accountEditors`) stays closed to apps.
- Scopes can now carry queries of their own next to the ones every app may run.
- No long-lived bot token: it would meet the same rule, and app sign-ins already renew with their refresh token.

## Consequences
- What a bot does for an editor is logged under the account whose token it uses, not under the editor.
- An app that wants it adds the scope in its settings; people who signed in before have what they allowed then, and see the new line the next time they approve the app.
- Staff permissions still never count for an app, so an app can't switch the set of a channel its user only reaches as staff.
