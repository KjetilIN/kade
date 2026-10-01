-- Payments: exist only for orders whose status implies a payment happened
-- (paid/shipped/delivered), plus a minority of cancelled orders that were
-- cancelled *after* paying (and thus refunded). Pending orders and most
-- cancelled orders get no payment row at all, which is what structurally
-- prevents a pending order from ever having a shipment later on.
WITH computed AS (
    SELECT
        o.id AS order_id,
        o.status AS order_status,
        CASE WHEN o.status = 'cancelled' THEN 'refunded' ELSE 'completed' END::payment_status AS status,
        o.total_amount AS amount,
        (ARRAY['credit_card', 'paypal', 'debit_card'])[1 + floor(random() * 3)::int] AS method,
        o.created_at + (interval '5 minutes' + random() * interval '47 hours 55 minutes') AS paid_at
    FROM orders o
    WHERE o.status IN ('paid', 'shipped', 'delivered')
       OR (o.status = 'cancelled' AND random() < 0.3)
)
INSERT INTO payments (order_id, status, amount, method, created_at, refunded_at)
SELECT
    order_id,
    status,
    amount,
    method,
    paid_at,
    -- refunded_at is derived from this row's own paid_at (not order_created_at)
    -- so it can never fall before the payment it refunds.
    CASE WHEN order_status = 'cancelled' THEN paid_at + interval '1 day' + random() * interval '4 days' ELSE NULL END
FROM computed;
