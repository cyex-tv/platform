-- Shop pause switch, shop banner and one-off Polar products for one-item orders (ADR 0076).
-- Additive: one settings row, one column on shop_orders and an index for the archive sweep.

-- 1. `shop_settings`: one row. `paused` stops new checkouts (one item and carts); payments of
--    checkouts made before still go through. The banner is shown at the top of /shop only.
CREATE TABLE shop_settings (
    id               boolean PRIMARY KEY DEFAULT true CHECK (id),
    paused           boolean NOT NULL DEFAULT false,
    paused_at        timestamptz,
    -- Null: no banner.
    banner_text      text,
    banner_link      text,
    banner_tone      text NOT NULL DEFAULT 'info'
                         CHECK (banner_tone IN ('neutral', 'info', 'warning')),
    banner_enabled   boolean NOT NULL DEFAULT false,
    banner_starts_at timestamptz,
    banner_ends_at   timestamptz,
    -- Goes up whenever the banner's text, link or tone changes, so a dismissed banner shows again.
    banner_version   integer NOT NULL DEFAULT 0 CHECK (banner_version >= 0),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    updated_by       uuid REFERENCES accounts (id) ON DELETE SET NULL
);

INSERT INTO shop_settings DEFAULT VALUES;

-- 2. One-item Polar orders get a one-off product of their own, as carts do (ADR 0073), so a shop
--    item needs no Polar product. The worker archives those too; an item's own product (orders
--    from before, `polar_product_one_off` false) is never archived.
ALTER TABLE shop_orders
    ADD COLUMN polar_product_one_off boolean NOT NULL DEFAULT false;

CREATE INDEX shop_orders_to_archive_one_off ON shop_orders (id)
    WHERE polar_product_one_off AND polar_product_id IS NOT NULL
      AND polar_product_archived_at IS NULL AND status <> 'pending';
