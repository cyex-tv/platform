# 0107: One page for a set, and deleting used-up codes

- Status: accepted (the owner's request, 2026/12/28)
- Date: 2026/12/28
- Amends: ADR 0014 (who edits a set), ADR 0047 (codes), ADR 0093 (offline screens), ADR 0103 (slots)

## Context

A set had two pages: `/sets/<id>` for everyone and an older editor under `/me/sets`. The editor fell behind the rest of the site, and links kept leading to it. Redeem codes could be disabled but never removed, and the admin rail had no number on Offline screens.

## Decision

**One page.** `/me/sets` and `/me/sets/<id>` are gone, without a redirect. Everything they did is on `/sets/<id>`, for whoever may do it: the tabs Emotes, Add emotes, Themes and Activity, and an Edit button for name, capacity and tags. The set's menu only copies its link or ID, makes it active on a channel, or deletes it.

**Tags.** A set has up to 10 tags, by the rules of emote tags (`EmoteSet.tags`, `UpdateSetInput.tags`). Whoever may rename a set may change them, on a personal set too.

**Slots.** The rule of ADR 0103 stays: a set at its owner's maximum grows when more slots unlock, a smaller or larger one is left alone. Setting the capacity by hand first catches up with what is unlocked, so a set put back to the maximum is at the real one and grows with it from then on.

**Active icon.** An emote in one of your own channels' active sets has a small icon on its tile, everywhere. The label with a set's name is gone; it said nothing inside that set.

**Codes.** `deleteCodeBatch` removes a disabled batch with its codes and the list of who used them. What people got from it stays theirs. It is refused while the batch is enabled (`codes_active`). A checkout still open for one of its codes doesn't stop it: the checkout is closed at Stripe, and one that was finished just before still gives its free days (ADR 0110). It needs `codes.delete`, which is not part of `codes.manage`, and is audited.

**Offline screens.** `reportedOfflineScreens` counts the screens with open reports, for the admin rail.

## Consequences

- Old links to `/me/sets` answer 404.
- After deleting a batch, the audit log still has that it was made and deleted, but the list of who redeemed its codes is gone for good.

## Amendment, 2026/12/29

- A code that was used can't be made again after its batch is deleted (`code_taken`). Only its hash is kept, in `used_codes`. Before, a custom code could be made anew and used a second time by the same people. A code nobody used is free again.
- A checkout that ran out without an answer from the payment provider blocks the delete for four days, not one: Stripe tries for three days to tell us that it was paid.
- Staff can't raise their own sets above the slots their account has. The owner still can.
