# 0102: Subscriber reward runs an hour after midnight and noon

- Status: accepted (owner, 2026-12-27)
- Changes: 0050 (when the runs happen), 0056 (the run that closes a window)

## Context

The runs were at 00:00 and 12:00 Europe/Berlin. A monthly step scheduled for the first minutes of a month missed the midnight run and reached subscribers 12 hours later.

## Decision

- The runs are at **01:00 and 13:00 Europe/Berlin**. Neither time is ever skipped or repeated by a clock change.
- A window usually ends at midnight, and the midnight run used to give its step one last time. Now a scheduled run also gives the steps that ended **as planned up to an hour before it**, only to accounts that had a running subscription when the step ended. Whoever qualified in the afternoon of the last day still gets it, and whoever subscribed after midnight doesn't get last month's.
- A step ended by hand ("End now", or replaced by one launched at once) stops at once. It is recognised by its last change being no earlier than its end.

## Consequences

- A step starting between 00:00 and 01:00 is given at 01:00. Someone who subscribes in between gets it then too.
- No API or schema change: `nextRunAt` says the new times.
