-- Shipments: exist only for shipped/delivered orders, chained off each
-- order's own payment (guaranteed to exist for these statuses per
-- 08_seed_payments.sql) so shipped_at always falls after paid_at, and
-- delivered_at is derived from this row's own shipped_at so it always falls
-- after it. Tracking numbers are only ever assigned here.
--
-- Carrier/prefix is picked via a shared-index lookup over parallel arrays
-- (computed as a plain SELECT-list expression over the real orders/payments
-- rows), not an uncorrelated "JOIN LATERAL (... ORDER BY random() LIMIT 1)"
-- -- the latter can be evaluated once by the planner and its single result
-- reused for every shipment instead of varying per row.
WITH pools AS (
    SELECT array_agg(carrier) AS carriers, array_agg(prefix) AS prefixes, count(*) AS n
    FROM _gen.tracking_prefix
),
computed AS (
    SELECT
        o.id AS order_id,
        o.status AS order_status,
        1 + floor(random() * pools.n)::int AS carrier_idx,
        p.created_at + (interval '4 hours' + random() * interval '4 days 20 hours') AS shipped_at
    FROM orders o
    JOIN payments p ON p.order_id = o.id
    CROSS JOIN pools
    WHERE o.status IN ('shipped', 'delivered')
)
INSERT INTO shipments (order_id, status, carrier, tracking_number, shipped_at, delivered_at)
SELECT
    c.order_id,
    CASE WHEN c.order_status = 'delivered' THEN 'delivered' ELSE 'in_transit' END::shipment_status,
    pools.carriers[c.carrier_idx],
    pools.prefixes[c.carrier_idx] || lpad(floor(random() * 9999999999)::bigint::text, 10, '0'),
    c.shipped_at,
    CASE WHEN c.order_status = 'delivered' THEN c.shipped_at + interval '1 day' + random() * interval '6 days' ELSE NULL END
FROM computed c
CROSS JOIN pools;
