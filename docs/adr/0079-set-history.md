# 0079. Set activity and recovery

The set editor shows the last 100 individual slot edits, newest first. Each direct add, removal and rename is recorded in its transaction. A replacement produces two actions. A restore produces one. The feed is available to people who can edit entries. Deleted accounts lose their attribution. The UI groups actions by actor and verb for ten minutes from the newest edit in each group. Interleaved edits keep separate windows.

Only owners can preview and restore membership and aliases. The seven most recent midnights use CET year-round (UTC+1). The first eligible midnight follows both set creation and migration. The browser formats each instant locally.

A trigger saves the pre-edit map of names to emote IDs on the first membership change of a day. For a quiet date the next saved map is identical, or the live map if nothing has changed since. This avoids a midnight scan and survives a stopped worker. The change-log cleanup job also removes expired maps. Every read enforces the date window independently.

The preview counts changed slots. A rename removes one slot and adds one. Restore locks the set, checks the preview version and exact timestamp, and changes only the differing slots, with one event for all of them. Ordinary eligibility, name and capacity checks still apply: an emote that is gone or not allowed any more stays out, and the preview (`unavailable`), the activity line and the audit row say how many. A restore counts as 10 of the 300 set edits an account has a minute. Set properties, channel bindings, schedules and editors remain unchanged.
