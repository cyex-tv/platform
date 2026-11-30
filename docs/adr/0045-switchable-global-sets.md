# 0045: Switchable global sets

- Status: accepted (owner decision of 2026/11/30)
- Date: 2026/11/30
- Builds on: D12 (the global set), 0005 (live updates), 0017 (sets), 0035 (lookups and caching)
- See also: 0044 (event sets)

## Context
There was one global set, made on first use and found as "the set of kind `global`". The owner wants seasonal versions of the global emotes ("Global", "Global – Winter", "Global – Halloween") and to switch between them, now or at a set time, without clients changing anything.

## Decision
- **Several global-kind sets may exist; exactly one is active.** The one-row table `global_set_state` names it (`active_set_id`). The unique index that allowed one global set is dropped. The migration points the state at the existing global set.
- **Every read of the global set answers the active one**: GraphQL `globalSet` and `GET /v1/sets/global` keep their shape. Staff with `global_set.edit` edit any global set (the inactive ones too) with the normal set mutations.
- **Permissions**: making, editing and deleting global sets stays `global_set.edit`; picking the active one (now, by schedule, cancelling a schedule) is the new, separate permission `global_set.switch`, so a role can edit seasonal sets without switching what every chat shows. The migration gives `global_set.switch` to every role that allows `global_set.edit`. Reading `globalSets` takes either.
- **Staff operations** (audited):
  - `globalSets` (`global_set.edit` or `global_set.switch`): every global set (oldest first, with emote counts), `activeId`, and the pending `schedule`;
  - `createGlobalSet(name, copyFrom)` (`global_set.edit`): a new inactive global set, empty or a copy of another global set's emotes (names and zero-width kept);
  - `setActiveGlobalSet(id)` (`global_set.switch`): switch now; drops a pending schedule;
  - `scheduleGlobalSet(id, startsAt, endsAt)` (`global_set.switch`): switch at `startsAt` and, with `endsAt`, back to the set active when it was scheduled; replaces a pending schedule;
  - `cancelGlobalSetSchedule` (`global_set.switch`);
  - `deleteSet` deletes a global set that is neither active nor named by the schedule (`set_in_use` otherwise).
- **Schedules take effect to the second for reads**: the active ID is computed as "a due switch back, else a due switch, else the stored one". Every api instance also runs a minute loop that writes a due switch down under the state row's lock (one instance does it), publishes the event and forgets cached reads. So a client polling `/v1/sets/global` may see the old set for at most its cache time plus a minute.
- **Live updates**: a switch publishes `global.set_changed` (`set_id` the new active set, `previous_set_id` in the payload) on the new topic `global` and on the `set:` topic of the set that was active, so clients already watching the global set learn of it. Every instance drops its cached global set.
- The admin page for the global set lists the global sets, creates one (optionally as a copy of the current one), sets one active and schedules a switch with an optional way back.

## Consequences
- `sets::ensure_global` no longer means "the set without owner": it reads the state row (and makes the first set and the row on first use). Event sets (ADR 0044) also have no owner, which is why nothing may read "no owner" as "global".
- Old clients keep working: they read the global set as before and see the switch on their next read; only clients that watch `global` or handle `global.set_changed` switch live.
- Deleting the active or a scheduled global set is refused, and the foreign keys on `global_set_state` keep it so.
