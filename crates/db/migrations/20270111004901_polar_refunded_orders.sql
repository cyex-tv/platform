-- Subscription orders Polar refunded in full before their payment was handled here (ADR 0049).
-- Additive. A later `order.paid` for one of them grants nothing: delivery order isn't
-- guaranteed, and a payment that failed here once comes back as a retry after the refund.
CREATE TABLE polar_refunded_orders (
    polar_order_id        text PRIMARY KEY CHECK (char_length(polar_order_id) BETWEEN 1 AND 100),
    polar_subscription_id text CHECK (char_length(polar_subscription_id) <= 100),
    refunded_at           timestamptz NOT NULL DEFAULT now()
);
