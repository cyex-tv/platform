# 0070: Standing settings

- Status: accepted (owner decision of 2026/12/11: tune upload standing at runtime, with its own permission)
- Date: 2026/12/11
- Builds on: 0041 (uploader karma and its amendments), 0010 (roles and permissions), 0063 (seasonal links)

## Context
Upload standing (ADR 0041) runs on fixed numbers: instant approval at 100 points, a floor of -50, +1/+2/+3 per approval by streak, -3 for a denial or unlisting, -10 for a removal, -10 for every 30 days without an upload (never below 0 by time alone), +1 per import, and 0 points to suggest seasonal links. They lived as constants in the api, so changing one meant a release. The owner wants to tune them while the site runs.

## Decision
- **One settings row**, `standing_settings`, holds every number. Its column defaults are today's numbers, so nothing changes until someone saves different ones. `karma::Rules::DEFAULTS` is the same set in the code (and the fallback if the row is missing).
- **Ranges**, checked by the api before saving (`bad_standing_settings`, naming the field and its range) and again by the table's CHECKs:
  threshold 1 to 10.000; floor -1.000 to 0; decay floor from the floor to below the threshold; seasonal minimum from the floor to the threshold; denied penalty 0 to 1.000; removed penalty from the denied penalty to 1.000; decay points 0 to 1.000 (0 turns decay off); decay days 1 to 365; imported points 0 to 100; step points 0 to 100 each; step 1 ends at a streak of 1 to 9.999, step 2 after step 1 and up to 10.000. Stored points may go down to -1.000 (the constraint on `uploader_karma.points` was relaxed from -50).
- **Never rewrites stored points.** Reads use the rules of the moment (points under a raised floor read as the floor); an account's next change stores what the rules say. A lower threshold grants instant approval on the next read.
- **Propagation.** Every api instance keeps the settings for 30 seconds. A change drops them at once on its own instance and publishes a `cache.forget` event (`standing`) so the others drop theirs as their feeder hands it over; a read that started before the change never stores what it loaded (the announcement cache's generation guard). Karma writes read the settings through their own transaction's connection, without a lock.
- **GraphQL.** `standingSettings` and `standingSettingsDefaults` are public (the numbers are on the guidelines anyway); `updatedBy` is shown only to callers with the permission. `setStandingSettings(input)` saves every number at once.
- **Permission** `standing.settings` ("Tune standing"), given to the built-in Admin role by the migration. Each change is audited as `standing.settings_changed` with every number before and after; saving the same numbers changes nothing.
- **Website.** An admin page under People (`/admin/standing`) edits the numbers with the same ranges as the api. The profile's standing and the guidelines quote the live numbers, showing today's until they load (the guidelines stay prerendered with them).

## Consequences
- Tuning needs no release, and stays inside bounds that keep the rules coherent.
- Another instance may use the old numbers for a moment after a change (at most 30 seconds if its feeder misses the event).
- An account's stored points can sit below a raised floor until its next change; every read shows the floor.

## Amendment 1 (2026/12/29)

The number for imports is gone from the settings: imports earn nothing (ADR 0041, amendment 5).
