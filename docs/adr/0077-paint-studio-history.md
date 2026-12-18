# 0077: The paint generator history is kept per account

- Status: accepted (owner request of 2026/12/18: "implement a memory so a user's recently generated paints survive a reload or even a redeploy, always remembered for each user that generated paints")
- Date: 2026/12/18
- Builds on: 0015 (cosmetics), 0010 (permissions)

## Context
The admin paint studio's generator kept its history (up to 50 results, plus locked ones) in the page only: a reload, another browser or a redeploy lost it.

## Decision
- **Stored on cyex.tv, per account.** New table `paint_studio_history` (migration `paint_studio_history`, additive): one row per account, `entries jsonb` (an array) and `updated_at`. Deleting an account deletes its row.
- **API.** `paintStudioHistory: String!` (the saved JSON text, `[]` when none) and `savePaintStudioHistory(history: String!): Boolean!` (replaces it). Both need `cosmetics.manage`, the permission that opens the studio. The API checks only the outer shape: a JSON array of up to 200 objects in 256 KB (`bad_studio_history`, 400). What an entry holds is the studio's business. Not audited: a scratch list only its owner sees, with no effect on the site.
- **Whole paints, not seeds.** Each entry keeps the full generated paint (its gradient, or its animation document) with its settings, seed and lock. A later generator may make a different paint from the same seed, and a kept paint has to stay the one that was liked.
- **Saving.** The studio loads the history when the generator opens and saves it 0.8 s after a change (generate, lock, clear) and when the studio closes. Nothing is saved before the load finishes, so an empty page never overwrites a kept history. Over the size, the oldest unlocked entries are dropped first. The newest kept paint is shown on open instead of generating a new one.
- A failed load or save is shown under the history; new paints are still kept on the next save.
