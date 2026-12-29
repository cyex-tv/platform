# Takedowns on cyex.tv

How cyex.tv handles images that must not be there: someone else's copyrighted work, personal images, illegal content, or anything against the platform rules of Twitch or Kick.

## Reporting

- **cyex.tv users:** report an emote from its page (Report, with a reason). Reports go into a queue that moderators work through.
- **Everyone else (rights holders, people in an image, authorities):** email **abuse@cyex.tv** with:
  - the emote's URL (`https://cyex.tv/emotes/<id>`) or its CDN URL (`https://cdn.cyex.tv/emotes/<hash>/…`);
  - what the problem is, and for copyright, what work it copies and that you hold the rights or act for whoever does;
  - how to reach you.

We answer within a few days, and act sooner on illegal content.

## What a takedown does

Taking an emote down needs the `emotes.takedown` permission. It works in any state, also for an emote that was deleted or merged. It happens in one step, and the audit log records who did it and why.

1. **The image goes everywhere it is used.** Uploads of the same file share it, so every emote made from that image is taken down, not just the reported one. A report lists other accounts' emotes made from the file, and the answer lists what was taken along.
2. **It shows nowhere from then on, and leaves every set.** Connected clients (the deck, the extension, chat clients) are told live (`emote.updated`, then `set.emote_removed`) and drop it. In more than 500 set slots, the worker takes it out of the sets right after, a few sets at a time and with one event for each.
3. **It can't come back.** The file goes on cyex.tv's block list: uploads and imports of the same file, of another file with the same pixels, and of near copies (by the perceptual hash, dHash) are refused. The dHash of a blank picture says nothing, so it isn't used. A taken-down emote can't be restored.
4. **The files are deleted** from storage, and their folder on the CDN is purged from Cloudflare's cache. A deletion that fails is tried again until it works, with an error in the worker's log.
5. **The owners are told,** with the reason staff gave or a neutral one, in their cyex.tv notifications. They never read the reporter's words.
6. **Open reports on it are closed** as actioned.

A dismissed report leaves the emote as it is; that is audited too.

**When only one emote is the problem,** its name for example, a report can end with that emote rejected (`REJECT_EMOTE`, `emotes.review`) or deleted (`DELETE_EMOTE`, `emotes.delete_any`) alone. Nothing is blocked, and other emotes made from the file stay.

**With only a CDN URL,** `emotesOfFile(sha256)` finds the emotes made from the file: the hash is the folder in the URL.

**A file blocked by mistake** is found with `blockedEmoteFiles` (`emotes.blocks_view`) and taken off the list with `liftEmoteFileBlock` (`emotes.blocks_lift`), audited. Emotes that were taken down stay down; the file can be uploaded again, and a deletion still being tried then leaves it alone.

## Deleted emotes

An emote its owner deletes shows nowhere from then on and leaves every set. Staff can restore it for 7 days. After that its files are deleted from storage and the CDN, unless another emote uses them.

## Accounts

Holders of `users.restrict` can block an account's uploads, or the whole account (no sign-in; its sessions end at once), also while the account waits for its deletion. The owner's account can't be restricted. Every restriction is audited.

## For the operator

- The takedown runs from the admin pages (Phase 6) or GraphQL: `resolveReport(action: TAKE_DOWN)` or `takedownEmote(id, reason)`.
- CDN purging needs `CYEX_TV_CLOUDFLARE_ZONE_ID` and `CYEX_TV_CLOUDFLARE_PURGE_TOKEN` (an API token with Cache Purge on the zone) in `worker.env`, and in `media-worker.env` for offline screens. Without them the files are still deleted, but Cloudflare can go on showing its copies for up to a year.
- The purge names the file's folder (`cdn.cyex.tv/emotes/<hash>/`), so copies asked for with a query, such as resized ones, go too. If the zone refuses to purge by prefix, each file's own URL is purged instead, and the log says so.
- To see that a picture is gone, ask for its address: `curl -sI https://cdn.cyex.tv/emotes/<hash>/4x.webp` answers `404` within a minute or so. A file has only this one address, and its sizes, where the resize Worker runs, go with it.
- When storage or Cloudflare doesn't answer, the worker tries again for as long as it takes, and the alert `removals` says so (infra `docs/monitoring.md`). The usual reason is a purge token that expired or was replaced: put the new one into `worker.env`, `media-worker.env` and `api.env` and restart them.
- The encrypted off-host backup keeps a removed picture for 14 more days (infra `docs/backups.md`). For illegal content that must not stay anywhere, delete it there too, as the user whose crontab has the backup. The original is under `originals/<hash>`, the files made from it are under `emotes/<hash>/`:
  ```bash
  set -a; . /srv/cyex-tv/infra/env/backup.env; set +a
  rclone delete "$CYEXTV_BACKUP_CRYPT_REMOTE" --include '*<hash>*' --include '*<hash>*/**' --dry-run    # look, then without --dry-run
  ```
- Restoring an older database dump undoes the takedowns made since. The runbook has the step that repeats them (infra `docs/restore-production.md`).
- Legal requests that need more than a takedown (data requests, court orders) go to the owner.
