-- The layout of the shop page (ADR 0119). Additive: one row, written when staff first save one.
CREATE TABLE shop_layout (
    id         boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Goes up with every save; a save names the version it started from.
    version    integer NOT NULL DEFAULT 0 CHECK (version >= 0),
    -- The items that are in no row: a shelf for each kind, or one grid.
    rest       text NOT NULL DEFAULT 'shelves' CHECK (rest IN ('shelves', 'grid')),
    -- The rows, as the api checked them.
    rows       jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(rows) = 'array'),
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL
);
