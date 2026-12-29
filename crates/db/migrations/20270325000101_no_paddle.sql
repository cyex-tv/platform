-- Paddle is gone (ADR 0108). Every order stays; those it took say so as `retired`.

-- Codes that opened a Paddle checkout first would give their rewards for nothing without it: they
-- are turned off and over for good (so turning one on again gives nothing), and the uses their
-- open checkouts hold are let go.
UPDATE code_batches
   SET disabled_at = coalesce(disabled_at, now()),
       expires_at = least(expires_at, now()),
       starts_at = CASE WHEN starts_at < now() THEN starts_at END
 WHERE requires_checkout;
UPDATE code_redemptions r SET status = 'canceled', held_until = NULL
  FROM redeem_codes c JOIN code_batches b ON b.id = c.batch_id
 WHERE c.id = r.code_id AND b.requires_checkout AND r.status = 'pending';
ALTER TABLE code_batches
    DROP CONSTRAINT code_batches_checkout_price,
    DROP COLUMN requires_checkout,
    DROP COLUMN checkout_price_id;

DROP INDEX IF EXISTS shop_orders_to_cancel;
ALTER TABLE shop_orders DROP CONSTRAINT IF EXISTS shop_orders_provider_check;
UPDATE shop_orders SET provider = 'retired', checkout_url = NULL WHERE provider = 'paddle';
ALTER TABLE shop_orders
    ALTER COLUMN provider SET DEFAULT 'polar',
    ADD CONSTRAINT shop_orders_provider_check
        CHECK (provider IN ('polar', 'stripe', 'retired')),
    DROP COLUMN paddle_price_id;
ALTER TABLE shop_items DROP COLUMN paddle_price_id;

-- The webhook events handled already, of every provider.
ALTER TABLE paddle_events RENAME TO payment_events;
ALTER TABLE payment_events RENAME CONSTRAINT paddle_events_pkey TO payment_events_pkey;
ALTER INDEX paddle_events_received RENAME TO payment_events_received;
