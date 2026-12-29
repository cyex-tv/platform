# 0065: Channel set schedules

- Status: accepted (owner decision of 2026/12/11: build it small and easy to understand; it may be removed later)
- Date: 2026/12/11
- Builds on: 0005 (live updates), 0014 (account editors), 0017 (sets), 0045 (switchable global sets)
- See also: 0063 (seasonal emotes)

## Context
Some channels switch their active set by hand at fixed times: a night set every evening, a subathon set for a weekend. The owner wants this automated, with the focus on being easy to use and understand, and is not sure how often it will be used. So it is small, and kept apart so it can be removed.

## Decision
- **Two kinds only.** A one-off switch ("Subathon from 2026/12/18 18:00 until 2026/12/21 08:00", at most 31 days, starting at most a year ahead) and a weekly repeat ("Night every day 23:00-07:00": picked days, a start and an end time; an end at or before the start is the next morning).
- **Times are wall-clock times in the owner's IANA time zone**, stored with each schedule (the site sends the browser's zone). Across a DST change a nightly window is an hour shorter or longer. A start in the skipped spring hour moves forward by the gap; a time that happens twice in autumn is the first; a window whose start moves past its end that way is skipped that night. The time zone database is bundled (`jiff`), so every machine applies the same rules.
- **Back to the normal set.** When a window starts, the active set at that moment is remembered as the normal set; when it ends, the channel goes back to it (or to no set, if it had none). Back-to-back windows keep the first normal set.
- **A hand pick wins until the next scheduled start.** Picking a set by hand while a window runs makes that set the normal one, so the window's end changes nothing; the next window starts as usual.
- **Overlaps are refused when saving** (`schedule_overlap`), with a message naming the other schedule and when they meet. Clashes are looked for a year ahead (and to the end of a one-off), so weekly schedules in zones that change their clocks on different dates are caught too. Touching windows (07:00 end, 07:00 start) are fine. At most 10 schedules per channel (`bad_schedule`).
- **Who:** the channel's owner and their account editors with `schedules` (ADR 0014, amendment 2026/12/22; until then `sets` or `channels`, who may pick the active set by hand and still read the schedules); an editor's grant must cover the scheduled set. Only the owner's own channel sets can be scheduled, and none that staff hid (0017); a set given away, hidden or deleted stops being scheduled (deleted: its schedules go with it), and a channel whose normal set was hidden goes back to no set.
- **The switch is a hand switch.** It takes the same path as `updateChannelSettings` (`catalog::switch_active_set`), so clients get the normal `channel.active_set_changed` event and nothing new to handle. Scheduled switches are audited as `channel.set_schedule_switched` (no actor), outside the public activity feed so a nightly switch doesn't fill it; adding and removing a schedule are audited with their actor.
- **Timing as in 0045:** every api instance runs a minute loop that applies due windows; the channel row's lock (taken before the schedule state, the same order a hand pick takes) lets one instance switch. Saving, removing and reading the schedules apply due windows first, so the page is exact and a schedule added inside its window starts at once.
- **GraphQL:** `channelSetSchedules(platform, id)` (the schedules, the active set, the running schedule and the next change), `addSetSchedule(platform, id, input)`, `removeSetSchedule(platform, id, scheduleId)`. No edit: remove and add again.
- **One block on the Channels page**, under the active set: a one-line explanation, "Now: Main. Night starts today at 23:00.", the schedules as sentences with Remove, and Add schedule opening a small dialog (set, every week or one time, days, from and until).

## Data
- `set_schedules(id, channel_id, set_id, kind, time_zone, starts_at, ends_at, days, start_minute, end_minute, created_by, created_at)`; `days` bit 0 is Monday.
- `set_schedule_state(channel_id, running_id, running_from, normal_set_id, updated_at)`: the window being run (no foreign key, so a schedule removed mid-window is noticed and the channel goes back) and the set to go back to.

## Removing it
Drop the two tables, `apps/api/src/set_schedules/`, `gql/set_schedules.rs` and its two lines in `gql/mod.rs`, the minute loop in `main.rs`, the `hand_pick` line in `catalog::update_channel_settings`, and on the site `lib/channels/`, `queries/set-schedules.ts` and the one line on the Channels page.

## Consequences
- Old clients need nothing: a scheduled switch looks like a hand switch.
- A switch may land up to a minute late (the loop), or at once when someone opens the page.
- Owners who travel keep their schedules in the zone they were made in; the list says the zone when it isn't the viewer's.
