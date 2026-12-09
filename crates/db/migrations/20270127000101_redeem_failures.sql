-- Wrong redeem codes counted per key (an account or an IP), so the lockout (ADR 0016) survives a
-- restart and is shared by every instance. Additive: a new table. `window_start` is the first
-- failure of the current window; rows older than the window are dead and get deleted.
CREATE TABLE redeem_failures (
    key          text PRIMARY KEY CHECK (char_length(key) BETWEEN 1 AND 200),
    failures     integer NOT NULL CHECK (failures > 0),
    window_start timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX redeem_failures_window ON redeem_failures (window_start);
