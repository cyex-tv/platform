-- The hashes of deleted redeem codes someone had used (ADR 0107), so the same code can't be made
-- again and used a second time by the same people. Never the code itself, nor who used it. Additive.
CREATE TABLE used_codes (
    code_hash  bytea PRIMARY KEY CHECK (length(code_hash) = 32),
    deleted_at timestamptz NOT NULL DEFAULT now()
);
