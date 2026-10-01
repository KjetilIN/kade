-- Order items: 1-4 line items per order (~150,000 rows total). Product
-- selection uses a shared-index lookup over parallel id/price arrays rather
-- than a per-row "ORDER BY random() LIMIT 1" against the products table,
-- which would be far slower at this row count.
--
-- The per-order item count is precomputed in order_item_counts (a plain
-- SELECT-list expression over the real orders rows) and then referenced by
-- the LATERAL generate_series below. Inlining "generate_series(1, 1 +
-- floor(random() * 4))" directly in the LATERAL, with no reference to a
-- real per-row column, lets the planner evaluate that bound once and reuse
-- it for every order -- every order would silently get the same item count.
WITH pools AS (
    SELECT array_agg(id) AS product_ids, array_agg(price) AS product_prices, count(*) AS n
    FROM products
),
order_item_counts AS (
    SELECT o.id AS order_id, (1 + floor(random() * 4))::int AS item_count
    FROM orders o
),
order_lines AS (
    SELECT
        oc.order_id,
        1 + floor(random() * pools.n)::int AS idx,
        1 + floor(random() * 3)::int AS qty
    FROM order_item_counts oc
    CROSS JOIN pools
    CROSS JOIN LATERAL generate_series(1, oc.item_count) AS item_n
)
INSERT INTO order_items (order_id, product_id, quantity, unit_price, line_total)
SELECT
    ol.order_id,
    pools.product_ids[ol.idx],
    ol.qty,
    pools.product_prices[ol.idx],
    pools.product_prices[ol.idx] * ol.qty
FROM order_lines ol
CROSS JOIN pools;

UPDATE orders o
SET total_amount = sub.total
FROM (SELECT order_id, sum(line_total) AS total FROM order_items GROUP BY order_id) sub
WHERE o.id = sub.order_id;
