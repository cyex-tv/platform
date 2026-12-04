# 0052: Cosmetic preview

- Status: accepted (owner request, 2026/12/02)
- Date: 2026/12/02
- Builds on: 0015 (chat cosmetics), 0016 (shop), 0050 (subscriber cosmetics)

## Context

A badge or a paint was only ever seen drawn on a name. Nobody could look at one closely, see its own name, or tell whether the shop sells it. In the picker, a click equips at once, which is risky on someone else's account.

## Decisions

1. **One component.** `CosmeticPreview` (lib/cosmetics) is the only preview. It is the existing `Popover` (anchored to what was clicked on desktop, the bottom sheet on phones), so Escape, outside click, focus return, placement and `aria-haspopup="dialog"` come from the shared pattern.
2. **What it shows.** A large render (the paint on the account's name at 34px, or the badge's original picture at 124px, enlarged in whole steps for small pixel art so it stays crisp), the cosmetic's own name and kind, how the account has it, the name on a dark and a light chat ground, and the shop item that sells it with its price. The shop row always has its height (a skeleton, then the link or "Not in the shop right now"), so nothing moves.
3. **Nothing new from the API.** It uses what the site already has: the paint and badge a profile shows (public), `myCosmetics` for the owner and editors with PROFILE (owned, worn, locked, reward lists), and `shopItems` (public) for the link. No schema change.
4. **No leaks.** The public view says only that the account wears it in chat. "Owned, not worn", "Locked" and "From a subscriber reward" appear only in the picker, which only the owner and editors with PROFILE open.
5. **Where it opens.**
   - A profile's painted name and its badge (everyone, own profile too).
   - The Cosmetics tab for anyone who is not an editor with PROFILE: the paint and the badge tiles, each with a visible "Preview" cue.
   - The picker, by press and hold, by the eye button on each tile, by Shift+Enter, and by a plain click on a locked tile.
6. **What a click does in the picker** (`clickIntent`, tested): own profile equips with no question; another account you edit asks first in the Confirm bubble ("Set lumen_fox’s paint to Aurora?", a plain primary action, not red); locked never equips. Confirm got three additive things for this: `ask()`, `tone="plain"` and `wide`.
7. **Press and hold** (`holdToPreview`): 450 ms with pointer events (mouse, touch, pen), cancelled by moving more than 10 px, a scroll, an early release or a pointer cancel. The click after the hold is swallowed so it never also equips. The tile has no iOS callout and no text selection, and only its own context menu is suppressed.
8. **Keyboard and discovery.** The eye button is on every tile on every device (tab stop only on locked tiles, whose radio is disabled; the others use Shift+Enter, `aria-keyshortcuts`). A hint line above the picker says how. In the question case the arrow keys only move focus: a radio group would otherwise change someone else's cosmetics unasked.
9. **Anchor.** The picker's radio covers its whole tile (invisible), so the panel and the question point at the tile and focus returns to the radio.

## Not decided here

Previewing something an account owns but does not wear, from outside the picker. The API hides it, and it stays hidden.

## Update 2026/12/04: a smaller preview

The owner found the preview showed too much and the eye button on each tile was not needed. Changes:

- The preview is a compact card (300px): the large render, the cosmetic's name, and the two chat samples. The title row, the kind line and the Worn / From / Access facts are gone. A locked cosmetic keeps one short line ("Needs a running subscription."). The shop link shows only when the cosmetic is on sale; there is no "not in the shop" note and no empty space reserved for it.
- The picker has no eye button. Whoever can change the cosmetics (the owner or an editor) opens the preview with a press and hold, or Shift+Enter on the focused tile. A locked tile has nothing else to do, so a click opens its preview, and the tile is a focusable button (Enter or Space) because its radio is disabled.
- On the Cosmetics tab for everyone else, a click anywhere on the tile opens the preview, with no "Preview" cue on it.
