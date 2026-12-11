# 0068: Emote modifiers

- Status: accepted (owner decision of 2026/12/11)
- Date: 2026/12/11
- Builds on: 0035 (lookups and caching)

## Context
Chatters want to change how an emote looks in a message: wider, flipped, ghosted, stacked on another emote. Other platforms already do this in different ways. BTTV uses prefixes (`w!` and the like) and FFZ has modifier emotes (separate emotes that change the one before them). Both need the modifier to be an emote of its own, or a prefix that can clash with a name.

## Decision
- **The syntax is `Name+code`**, chosen by the owner on 2026/12/11: an emote name, then one to three short codes, each after a `+`, no spaces (`KEKW+w`, `catJAM+f+rb`).
  - It reads left to right, needs no extra emotes and stays plain text in clients that don't know it.
  - It works on emotes from any provider, as long as the part before the first `+` is an emote the client shows in that chat.
- **Ten codes**: `w`, `t`, `f`, `fv`, `sm`, `g`, `o` (stack on the emote before) and the moving `s`, `sh`, `rb`. Codes are lowercase and case-sensitive. A repeated code counts once; more than 3, an unknown code or an empty part leaves the word as plain text. A message shows at most 8 modified emotes.
- **It is a client effect.** The API serves the table (`emoteModifiers`: code, name, moving) and each channel's setting; clients also carry the table as a fallback. The code table lives in `crates/shared/src/modifiers.rs`; the website's copy and look are in `apps/web/src/lib/emotes`.
- **Each channel chooses**: `all` (default), `still` (no moving codes) or `off`, in the channel read the clients already use. Moving codes also stop under reduced motion.
- **The spec is public** as a developer guide section, so third-party clients (mobile apps, other extensions) can implement it without us.

## Consequences
- A word like `a+w` that is a real emote name stays that emote: clients match whole words first.
- Third-party clients that don't know modifiers show the word as text; nothing breaks.
- New codes are added to the table and served through `emoteModifiers`; clients that don't know a code leave the word as plain text, so adding codes is safe.
- The 8 per message limit and the 3 code limit keep one message from filling the line with moving effects.
