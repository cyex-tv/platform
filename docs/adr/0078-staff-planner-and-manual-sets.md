# 0078. Staff planning and manual set switches

## Planner

The staff workspace at `/admin/planner` shows one shared task list. The roadmap groups the same tasks by milestone, ordered by the first matching deadline. Tasks without dates sort last. A deadline is a calendar date, so it stays the same across time zones.

The built-in Admin role starts with both permissions. Other roles need an explicit grant. `planner.view` reads the workspace. `planner.manage` also creates, edits and deletes tasks. Assigning someone gives them no access and sends no notification. An assignment is either a linked account or plain text. Blank text means unassigned. The API resolves the linked account’s current display name on read.

Each edit or deletion must match the stored revision. The task change and staff audit entry share a transaction. Only the action and task identifier appear in the audit log, keeping notes and assignments within the planner.

## Manual switches

A channel’s current choice can be any eligible set or none. The schedule controls use the existing channel settings mutation. A manual pick during a window replaces its return value. Future starts still run (0065).

One global set must always be active (0045). Disabling it requires choosing a replacement, defaulting to the return set during a timed window. With `keepSchedule: true` the admin page starts a scheduled global set early while retaining its end date. A change to a different baseline before the scheduled start keeps the start and updates the return target. Switching away during the window ends it immediately. Existing clients omitting the flag keep their previous behaviour.

These controls change whole sets. They leave event rewards, seasonal link approvals and ownership untouched.
