# 0058: Rich badge and paint animations, light to load

- Status: accepted (owner request, 2026/12/07)
- Date: 2026/12/07
- Builds on: 0012 (image encoding), 0025 (badge size ladder), 0026 (paint sharpness)

## Context
Badges and paints took at most 120 frames and 64 MP of frames (width × height × frames). Neither number was measured; both came from the cyex deck badge contract. The owner wants to upload badges and paints at their highest quality and have them load light for viewers: a page full of animated cosmetics must not make a stream on another monitor buffer, as a large 7TV cosmetics page can. Everything on screen should still animate, not only on hover. The owner avoids fast, flashing art anyway.

## Decision

### Uploads
- Badges and paints: at most **500 frames**, **10 seconds** a loop (frames under 20 ms count as 100 ms, as before) and **131 MP** of frames (512 × 512 × 500). 500 frames of 20 ms is exactly 10 s, the most a loop can hold. Badges stay at most 512 px; paints keep their own shape rules.
- The role ceiling for frames is 500, so a role can lower the number but not raise it past what 10 seconds can hold.
- Decoding stays frame by frame, so memory doesn't grow with the frame count; the 131 MP cap bounds the CPU time of one upload (about 4× the old cap, once per upload, in the worker).

### Files: small sizes play lighter
- Every file at most **128 px** tall (badges 18, 36, 72 and 128 px; paints 64 and 128 px tall) keeps at most one frame per **40 ms** slot (25 fps). A kept frame starts exactly when it did in the upload and shows until the next kept one, so the speed and the loop length don't change. 40 ms is four GIF ticks, so every browser shows the timing exactly. An upload at 25 fps or slower keeps every frame.
- 256 px, 512 px and the badge `original` keep every frame.
- A chat size over its cap (512 KB) is made again at 20 fps (50 ms slots), then at WebP quality 75 instead of 90, before the upload is refused. The refusal says what was tried. The upload check (`check_animated_scales`) runs the same passes, so it agrees with the job.
- Emotes (fixed rules, 0031) and profile pictures (0051) are unchanged.

### Pages: everything moves, little loads at once
- An animated badge or paint draws its still file (`_static`) at once, at the ladder size the page would pick.
- Its animated file is loaded off-DOM through **one queue for the page**: at most 4 animated downloads at a time, at low fetch priority, in the order tiles came on screen; a tile that leaves before its turn takes its request back; a failed file keeps the still and isn't retried; two tiles with the same file share one download.
- Once loaded, the animation shows while the tile is on screen (one shared IntersectionObserver, 200 px margin) and the tab is visible; off screen or in a hidden tab it shows its still again, so the browser can drop the decoded frames. Coming back costs no download (the file is cached).
- Reduced motion: the still only, nothing queued.
- Code: `apps/web/src/lib/cosmetics/animQueue.ts`, `anim.svelte.ts`, used by `BadgeIcon`, `BadgeOriginal`, `PaintedName` and the admin banner picker.

## Consequences
- A page's cost follows what is on screen, not how many cosmetics it lists, and downloads come as a steady trickle at low priority instead of a burst.
- Viewers never download heavier chat files than before: the caps are unchanged and a heavy animation is fitted to them.
- On a slow connection animations fill in over a few seconds after the stills.
- The cyex deck badge contract still says 120 frames; it is handed to the deck chat to follow these rules.
