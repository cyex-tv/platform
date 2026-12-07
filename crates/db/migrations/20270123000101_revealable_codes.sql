-- Revealable redeem codes (ADR 0059). Generated codes made from now on are also kept sealed with
-- a server key (ChaCha20-Poly1305, `CYEX_TV_CODES_KEY`), so staff with the new `codes.reveal`
-- permission can see them again in the batch panel. Codes are still looked up by `code_hash`
-- only; the sealed copy is never read when redeeming.
--
-- Additive: a nullable column (no table rewrite). Codes made before, custom codes (kept in `hint`
-- as typed) and codes made while no key is configured leave it NULL and stay hash-only.
-- `codes.reveal` goes to no role here: the owners add it.
ALTER TABLE redeem_codes ADD COLUMN code_sealed bytea;
