-- Orders: ~60,000 rows. Status is generated first via a weighted random
-- draw; every downstream script (payments, shipments) derives both
-- existence and timestamps from this status rather than being generated
-- independently, which is what keeps the whole order lifecycle consistent.
WITH pools AS (
    SELECT
        (SELECT array_agg(id) FROM customers) AS customer_ids,
        (SELECT count(*) FROM customers) AS n
),
generated AS (
    SELECT
        gs AS seq,
        pools.customer_ids[1 + floor(random() * pools.n)::int] AS customer_id,
        random() AS r,
        now() - (random() * interval '730 days') AS order_created_at
    FROM generate_series(1, 60000) gs, pools
)
INSERT INTO orders (customer_id, billing_address_id, shipping_address_id, status, created_at)
SELECT
    g.customer_id,
    ba.id,
    sa.id,
    CASE
        WHEN g.r < 0.05 THEN 'pending'
        WHEN g.r < 0.13 THEN 'cancelled'
        WHEN g.r < 0.21 THEN 'paid'
        WHEN g.r < 0.33 THEN 'shipped'
        ELSE 'delivered'
    END::order_status,
    g.order_created_at
FROM generated g
JOIN addresses ba ON ba.customer_id = g.customer_id AND ba.address_type = 'billing'
JOIN addresses sa ON sa.customer_id = g.customer_id AND sa.address_type = 'shipping';
