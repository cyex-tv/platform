# 0059: Revealable redeem codes, one string of 6 to 12 characters

- Status: accepted (owner request, 2026/12/07)
- Date: 2026/12/07
- Builds on: 0010 (roles and permissions), 0016 (shop and redeem codes), 0047 (code generator)

## Context
Generated codes were `PREFIX-XXXX-XXXX-XXXX` with 8 to 32 random characters (16 by default), shown once when made and then kept only as a sha256 and their last four characters. The owner asked for three things: codes of 6 to 12 characters as one string, without dashes or spaces; a permission that lets staff see codes already made; and a code creator laid out like the cyex deck's (sections on the left, a live preview of the code on the right). He also wants codes shareable as a link, `/redeem?code=XXXX`.

## Decision

### Format
- Every new code, generated or typed, is **one string of 6 to 12 characters**, upper case, no dashes or spaces. Generated codes take random characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no 0, O, 1, I or L). The creator picks the length; **10 by default** (about 49 random bits).
- A **prefix** stays possible but counts in the length and must leave at least **6 random characters** (so it is at most 6 long, and only on codes of 7 or more). Without a `length`, the API makes the code long enough for the prefix (10, or prefix + 6).
- A **custom code** is 6 to 12 letters and digits.
- Redeeming is unchanged: case, spaces and dashes are ignored, O reads as 0 and I/L as 1, and anything from 4 to 44 characters (the old shapes) is looked up, so every code made before keeps working.
- Guessing: 6 random characters are about 29 bits. Lockouts per account (5 in 15 minutes) and per IP (20 in 15 minutes) stay as they are; staff who want harder codes pick a longer length.

### Revealable codes
- Generated codes made from now on are also stored **sealed with a server key**: `CYEX_TV_CODES_KEY` (32 bytes, base64 or hex), ChaCha20-Poly1305 (the `chacha20poly1305` crate, pure Rust, Apache-2.0 OR MIT) with a random 96-bit nonce and the code's row ID as associated data, in the new nullable column `redeem_codes.code_sealed` (`1 || nonce || ciphertext`; the leading byte names the format for a later key or cipher). Lookups when redeeming still use only `code_hash`.
- Codes made before, custom codes (whose `hint` already is the code) and codes made while no key is set stay hash-only and show their last four characters (`…WRZT`).
- New permission **`codes.reveal`**: `revealRedeemCodes(batchId, page, perPage)` answers the codes of a batch in full (null for the ones not kept). It also passes the read check of the codes area. It is not part of `codes.manage`, and no role gets it by a migration: the owners add it. Every call is audited (`code_batch.codes_revealed`, with how many were shown, never the codes). Without a key the call answers `reveal_unavailable` (503).
- `RedeemCodeEntry.revealable` and `CreatedCodeBatch.revealable` tell the site which codes can be shown again; the panel offers Show codes and Copy, and the one-time view after creating says the codes stay revealable.
- Without the key configured, creation works as before and the API logs one warning at start. A malformed key stops the API at start. Losing or changing the key leaves sealed codes unreadable; they still redeem.

### Shareable links
- `/redeem?code=XXXX` fills the field; nothing is redeemed until the person presses Redeem. Signing in comes back to the same link, and a redeem that worked takes the code out of the address. The creator, the one-time view and the batch panel offer Copy link, built from `PUBLIC_SITE_URL`.
- What a code gives is not shown before redeeming: there is no lookup that answers for a code without using it, which would help guessing.

### Creator
- The creator mirrors the cyex deck's New code form: cards for Code (own-code tick, length slider and number, Regenerate, how many, prefix), Gives (one row per kind of reward with quick picks, added from chips, and the Paddle checkout gate), Valid (starts later, expires, uses per code and the two limits, each behind its tick box, the time zone named) and For staff (name and note with its counter), and a sticky live preview of the code as the person sees it with Cancel and Create under it. Generated codes in the preview are an example made in the browser; the server makes the real ones.

## Consequences
- Additive only: one nullable column, new fields and one mutation; no GraphQL field or error code changed meaning. The descriptions of `bad_custom_code`, `bad_length` and `bad_prefix` say the new ranges.
- The key is a new secret for the api's environment; keep it in the secrets manager with the others and back it up, or revealable codes become hash-only in effect.
- `cargo deny` checks the new crates (`chacha20poly1305`, `chacha20`, `poly1305`, `aead`, `cipher`, `universal-hash`, `zeroize`, ...), all Apache-2.0 OR MIT.
