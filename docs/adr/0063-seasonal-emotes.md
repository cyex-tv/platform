# 0063: Seasonal emotes

- Status: accepted (owner decision of 2026/12/09, after the clickable prototype)
- Date: 2026/12/09
- Builds on: 0017 (sets), 0005 (live updates), 0035 (lookups and caching), 0045 (switchable global sets)
- See also: 0044 (event sets), the review queue

## Context
Many channels swap emotes by hand for Christmas, Halloween or Easter: they find a seasonal version of each emote they use, swap it in, and swap it back weeks later. Nobody keeps a list of which emote is the seasonal version of which, so each channel redoes the search. The owner wants this automated: an emote can be marked as the seasonal version of another, and a channel can have its set switch over for a season and back without touching it.

The owner's first concept (a "seasonal emote" flag with an original link at upload, a moderator check of that flag, and a "Create seasonal set" button that copies the set with recommended or hand-picked versions) has the right core: the link from a version to its original. This ADR keeps that core and changes four things:
- the season is applied to the existing set instead of a copy;
- the switch is scheduled;
- names are kept;
- the recommendation is made hard to game.

## Decision

### Seasons
- **The seasons are a list curated by staff**: Christmas, Halloween, Easter, Lunar New Year, Pride and others. Each has a key, a name and a default window by month and day, and some move each year (Easter, Lunar New Year). Staff with the new permission `seasons.manage` add, rename, retire and delete seasons and set each year's dates. Deleting a season removes its links (the emotes stay); retiring keeps them (owner, 2026/12/09).
- **Users can't type a season name of their own**, so the links stay clean and searchable.

### Seasonal links
- **A link says "emote V is the `<season>` version of original O".**
  - It's made at upload (a "Seasonal version" checkbox reveals Season and a "Version of" emote picker with previews), or later from any emote's page ("Suggest a seasonal version").
  - The later route lets the community backfill the emotes that already exist. Without it, the feature starts empty.
- **Links attach to the original's family, not to one copy.**
  - Popular emotes exist as many near-identical uploads.
  - Moderators group them into a family. An image-similarity hash suggests members, and a moderator confirms them.
  - A channel using any copy of `peepoHappy` sees the versions linked to any member of its family.
- **A link has its own review, separate from the emote's.**
  - Moderators approve or reject the link, change its season or change its original. Rejecting the link leaves the emote's own approval untouched.
  - The review shows a similarity score between the version and the original. A low score needs a second moderator.
- **An approved link is locked to the exact image that was approved.** Replacing the emote's file sends the link back to review, and the version stops being served as seasonal until a moderator approves it again.
- **Making links is limited:**
  - an account needs a minimum age and good standing to suggest one;
  - suggestions are rate limited per account and per IP;
  - every link and review is audited.

### Seasonal overrides on the existing set
- **A season doesn't copy the set.** A set gets overrides: "while `<season>` is active, show version V in place of emote O". This means:
  - no extra set slot is used;
  - nothing drifts when the owner adds or removes emotes in December;
  - there's no second set to maintain.
- **The version is shown under the original's name in that set.** Chatters keep typing `peepoHappy` and see the Christmas picture. This uses the same per-set name the set already keeps for renamed emotes. Zero-width (overlay) emotes keep their flag.
- **The owner and set editors with edit rights pick the versions** in one flow: every emote that has at least one approved version, the recommended one already picked, the others in a strip, "Keep original", and "Accept all recommended". Emotes without versions aren't listed.
- **An emote removed from the set loses its override.** An emote added later shows up in the next pick, and gets the recommended version too if auto-apply is on.

### Schedule
- **Each set has its own season schedule.** Seasons start from the default dates. The channel can shift its dates and switch any season off. Times are in the channel's time zone.
- **While a window is open, every read of the set has the overrides applied.** That includes GraphQL, `GET /v1/sets/...`, chat sets and the extension. The active window is computed at read time to the second, as for global sets (0045).
- **The minute loop from 0045 also publishes the set-changed event** when a window opens or closes, and drops cached reads, so watching clients swap live.
- **"Turn back now"** ends the season early for that set.
- **A channel can also switch a season on and off by hand at any time** (owner decision of 2026/12/09). Switched on by hand, it stays on until it is switched off, or until the season's window ends when the channel picks "until the season ends".

### Recommendations and auto-apply
- **The recommended version of an original for a season is the one picked by hand in the most established channels.** An established channel is one with real chat activity and an owner account above a minimum age.
- **A version is eligible only after a minimum number of independent hand picks.** Staff can pin a recommended version or ban one from being recommended.
- **Auto-apply is opt-in per set.** With it on, the recommended versions are picked for the owner. Every set still has the following, with or without auto-apply:
  - a preview of every change before the season starts;
  - a notice a few days ahead ("Christmas starts on Dec 1 for this set: 18 emotes change");
  - one-click turn back.
- **A report on a seasonal link pulls it from recommendations at once,** until a moderator has looked at it.

### Permissions
- `seasons.manage` (new, staff): the season list and its dates.
- `seasonal.review` (new, moderators): approving and rejecting links, families, and recommendation pins and bans.
- Set owners and editors with edit rights: overrides, the schedule and auto-apply.

## Data (sketch)
- `seasons(id, key, name, default_start, default_end, retired_at)`, plus `season_years(season_id, year, starts_on, ends_on)` for the moving dates.
- `emote_families(id)` and `emote_family_members(family_id, emote_id, added_by)`.
- `seasonal_links(id, version_emote_id, family_id, season_id, state, file_hash, similarity, created_by, reviewed_by, second_reviewed_by, created_at)`.
- `set_season_overrides(set_id, season_id, original_emote_id, version_emote_id, picked_by, picked_at)`.
- `set_season_schedule(set_id, season_id, starts_at, ends_at, enabled, auto_apply, time_zone)`.
- `seasonal_recommendations`: a view or a cached table counting weighted hand picks, plus the staff pins and bans.

## Phases
1. **Links:** seasons, families, links, the link review (with similarity), suggesting a version from an emote page, and showing the versions on the emote page.
2. **Overrides and schedule:** the pick flow, the set's Seasons panel, the schedule, applying the overrides on reads, and the live switch.
3. **Recommendations:** weighted hand-pick counts, pins and bans, opt-in auto-apply, and the notice before the start.
4. **Clients:** a small "seasonal" mark in the extension and on emote tiles, and possibly an opt-out for viewers who prefer the originals.

## Phase 1 decisions (owner decision of 2026/12/09)

| Question | Decision |
|---|---|
| Similarity | The stored `files.dhash` (first frame). Score = round(100 × (1 − d/64)), d = fewest bits to any family member. No new image code. |
| Second moderator | A score below 70, or no score, needs a second, different moderator. |
| Copies | The same file as a family member, or as another version linked to the family, is refused (`version_same_file`). Within 4 bits shows "Near-identical: probably a copy". Uploading a version isn't stopped by pictures of the original's family; a link nobody approved yet excuses pictures that look alike, never an identical one (`duplicate_emote`). |
| Family suggestions | Same file, or a name trigram ≥ 0.5 within 8 bits; up to 24, closest first; never added automatically. |
| Who may suggest | Accounts at least 14 days old in good standing: no upload or report hold, not blocked, karma ≥ 0, roles allow `emotes.upload`. |
| Limits | 10 suggestions an hour per account, 30 per IP (in memory); at most 20 pending links per creator and 40 per 24 hours (in the database). Link reports share the emote report cap. `seasonal.review` holders skip the age, standing and hourly checks, still audited. |
| Who approves | Any reviewer, their own links included (owner decision, 2026/12/25; before that `own_link`); never one moderator twice (`second_moderator_needed`); a change of season or original resets the approvals; only once the version's own listing is approved (`version_not_listed`). |
| Manual approval | Every seasonal emote is approved by hand: an upload with the seasonal fields never gets instant approval, so its listing goes to the normal review queue. Links are never approved automatically. |
| Standing | Rejecting a link, changing its season or original, or a report on it never costs the uploader karma, a strike or a hold. The version's own listing approval earns the usual points; approving the link earns nothing extra. |
| Reports | A report pulls the link (not served) until a moderator keeps or rejects it. One a moderator kept stays served when the same person reports it again, or anyone within 30 days; it is still listed under Reported. Own table `seasonal_link_reports`, worked in the Seasonal review tab, not `/admin/reports`. |
| Seasons and IDs | Seeded: Christmas 12-01 to 12-26, Halloween 10-17 to 11-01, Pride 06-01 to 06-30, Easter and Lunar New Year as moving seasons. ULID IDs (no Snowflakes, ADR 0027). |

## Amendment of 2026/12/24: one set with themes (owner decision)

Phase 2 is built as **themes of a set** instead of overrides applied on reads. A channel keeps one set, and the set shows its normal emotes or one of its themes.

- **A theme** is for a season, or the owner's own with a name. It holds a version for any of the set's emotes; the rest stay normal. A season's theme starts with the approved versions of the emotes in the set; any other emote can be picked by hand. Up to 20 themes for each channel set.
- **Turning one on** writes the versions into the set's slots and keeps the normal emotes in `set_theme_normals`. Names stay. Reads, counts, history and clients need nothing new: they see a set whose emotes changed. The cost is a write for each version at the switch, instead of a lookup on every read.
- **It stays on** until it is turned off, until its season ends, or follows the season's dates by itself in a time zone. An automatic theme turned off by hand stays off for the rest of that season.
- **Adding a version while its theme is on** picks it for its original's slot. When the original isn't in the set, the original is added and the version shown, so switching back leaves the right emote.
- **The normal set is what counts elsewhere:** copies of a set, snapshots and restores use the normal emotes. A deleted version gives its slot back to the normal emote; a deleted original loses its slot.
- **Live updates:** a switch sends one `channel.active_set_changed` on the set's topics, also when the set is no channel's active one. A single slot that changes sends a removal and an addition.
- **Who:** everyone who may change the set's emotes.

This replaces `set_season_overrides` and `set_season_schedule` from the sketch above. Recommendations (phase 3) are unchanged and not built.

## Consequences
- **Reads change, the set doesn't.**
  - Sets keep their shape and their emote count.
  - Old clients see the seasonal picture under the same name without changing anything.
  - Clients that watch the set swap live.
- **Moderators get a new kind of work.** Link review is separate from emote review, so it needs its own queue tab and its own similarity data.
- **The recommendation can push one picture into many channels,** which is why it needs hand picks from established channels, a locked image, a report that pulls it at once, and opt-in auto-apply with a preview.
- **Families are new.** The extension, search and stats may want them later ("all copies of peepoHappy"), but this ADR uses them only for seasonal links.

## Open questions for the owner
1. Should viewers be able to opt out of seasonal versions (see the originals in every channel)?
2. Should the creator of an original be able to dispute or block seasonal versions of their emote?
3. How many hand picks before a version can be recommended (proposed: 5 established channels)?
4. Should channels without auto-apply get a one-time "Christmas versions are available for 18 of your emotes" notice?
