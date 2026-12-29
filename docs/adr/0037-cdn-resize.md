# 0037: Pictures at any listed width from the CDN

- Status: accepted (owner approved the media infrastructure, 2026/11/26); not live until the owner enables it
- Date: 2026/11/27
- Builds on: 0003 (storage and CDN), 0012 (encoding), 0025 (badge ladder)

## Context
Every picture is made at fixed sizes: emotes 1x to 4x, badges 18 to 512 px plus `original`, paints 64 to 512 px tall. A client that draws a badge at 28 px or an emote at 1.5x picks the next size up and lets the browser scale. The API review (future item 1) suggested resizing at the CDN on request, with a cache, keeping the fixed names. `cdn.cyex.tv` is `tv-cdn` (Caddy) behind the Cloudflare tunnel, with Cloudflare caching in front (infra `docs/self-hosted-cdn.md`).

## Decision
- **A Cloudflare Worker on `cdn.cyex.tv/*`** (infra repo, `cloudflare/cdn-resize/`) using Cloudflare Images transformations (`fetch` with `cf.image`). It changes nothing for a request without a query: those pass through to the origin exactly as before, so the fixed files, the cache rules and the takedown purge keep working. A query it doesn't know is refused: Cloudflare would keep the file under a second address that a takedown doesn't clear. The origin refuses every query for the same reason.
- **What can be asked**: `?w=` one of 16, 18, 20, 24, 28, 32, 36, 40, 48, 56, 64, 72, 80, 96, 112, 128, 144, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 1024 (a list, not a range, so the number of variants is bounded), and next to it `?format=` `webp`, `avif` or `auto` (AVIF when the `Accept` header has `image/avif`, else WebP; the answer then carries `Vary: Accept`). Never scaled up (`fit=scale-down`), animation kept (`anim`), metadata dropped. Any other parameter, a repeated one, a `format` without `w`, another method than `GET`/`HEAD`, or a path that isn't a picture file is `400`.
- **One source per picture**: a picture has over a dozen files, and every size of every one of them would be billed. Whichever file is named, its sizes are made from one: `4x.webp` of an emote (the largest every emote has), `512.webp` of a badge or paint. A `_static` name gives the first frame. That makes at most 28 widths × 2 formats per picture, and as many still ones.
- **Only our files, no SSRF**: the path must be `/emotes/<64 hex>/<name>.(webp|avif)` or `/cosmetics/(badges|paints)/<64 hex>/<name>.(webp|avif)`, the name letters, digits and `_` only. The original is fetched from `https://cdn.cyex.tv` plus that path, never from anything the client names; `/originals/` and `/uploads/` can't be reached. The resizer's own fetch of the original (`Via: image-resizing`) passes straight to the origin.
- **Caching**: one edge cache entry per picture, width and resolved format (`?w=<w>&format=<fmt>` on the source's URL), `Cache-Control: public, max-age=31536000, immutable`, like the files themselves: the sha in the path means the pixels behind a URL never change. A missing file is cached 60 s.
- **When no size can be made** (the month's free transformations are used up, the resizer fails, the picture lacks the source file), the answer is the file that was named, at its own size, cached for 5 minutes. A picture that is too big beats none.
- **Takedown**: the purge job removes the file's whole folder from Cloudflare's cache by prefix, the resized variants included. A zone that refuses to purge by prefix has only the files' own URLs purged, not the variants (their keys differ). So the Worker serves a cached variant only after a `HEAD` of its original, which the edge answers from its own cache for every live file; once the original is gone (deleted and purged by the takedown) the variant is dropped and answers `404`. A variant not yet cached can't be made either.
- **Clients don't change.** The ladder names stay, and the developer docs say `?w=` is available once enabled. No API field changes.

## Alternatives
- *A width range instead of a list*: every integer width is a separate variant to make and pay for; a list of the sizes clients draw at covers them.
- *Resizing in our own service* (an image proxy next to `tv-cdn`): more code to run and secure, and the host would do the work Cloudflare's edge does.
- *URL-format transformations* (`/cdn-cgi/image/width=48/...`): no place to validate parameters; any width and any source path on the zone could be asked for.

## Consequences
- Cloudflare Images transformations are billed per unique transformation each month; the list and the one source keep that bounded (at most 112 per picture, only those asked for). `/cdn-cgi/image/` on the zone is blocked by a WAF rule, as it would make any size for anyone (`docs/setup/owner-steps.md`).
- Animated AVIF output depends on Cloudflare; a client that needs an animation should ask `format=webp` (or rely on `auto` only for still files).
- Nothing is live until the owner enables transformations for the zone and deploys the Worker (`docs/setup/owner-steps.md`).
