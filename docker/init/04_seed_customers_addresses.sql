-- Customers: ~20,000 rows. Emails are derived from the generated name and
-- deduplicated with a window function (name combinations repeat well before
-- 20k rows), rather than relying on random suffixes that could still collide.
WITH pools AS (
    SELECT
        (SELECT array_agg(name) FROM _gen.first_names) AS first_names,
        (SELECT array_agg(name) FROM _gen.last_names) AS last_names
),
raw AS (
    SELECT
        gs AS seq,
        pools.first_names[1 + floor(random() * array_length(pools.first_names, 1))::int] AS first_name,
        pools.last_names[1 + floor(random() * array_length(pools.last_names, 1))::int] AS last_name
    FROM generate_series(1, 20000) gs, pools
),
with_email AS (
    SELECT
        *,
        lower(first_name || '.' || last_name) AS local_part,
        row_number() OVER (PARTITION BY lower(first_name || '.' || last_name) ORDER BY seq) AS dupe_rank
    FROM raw
)
INSERT INTO customers (first_name, last_name, email, phone, created_at)
SELECT
    first_name,
    last_name,
    CASE
        WHEN dupe_rank = 1 THEN local_part || '@example.com'
        ELSE local_part || dupe_rank::text || '@example.com'
    END,
    '(555) ' || lpad((floor(random() * 900) + 100)::text, 3, '0') || '-' || lpad((floor(random() * 9000) + 1000)::text, 4, '0'),
    now() - (random() * interval '730 days')
FROM with_email;

-- Addresses: every customer gets one billing and one shipping address, so
-- later scripts (orders) can always find both address types per customer.
-- City/state/zip come from a shared row index across three parallel arrays
-- so the triple never becomes internally inconsistent.
--
-- The index is computed as a plain SELECT-list expression over a real,
-- per-row-varying FROM clause (per_customer), then reused via a column
-- reference in the final SELECT below. An uncorrelated LATERAL subquery
-- (or a JOIN whose ON condition is a random() expression not tied to any
-- per-row column) can get evaluated once by the planner and its single
-- result reused for every row instead of varying per row -- do not use
-- either of those forms for per-row randomness in this file.
WITH pools AS (
    SELECT
        (SELECT array_agg(name) FROM _gen.streets) AS streets,
        (SELECT array_agg(city) FROM _gen.city_state_zip) AS cities,
        (SELECT array_agg(state) FROM _gen.city_state_zip) AS states,
        (SELECT array_agg(zip) FROM _gen.city_state_zip) AS zips,
        (SELECT count(*) FROM _gen.city_state_zip) AS csz_count
),
per_customer AS (
    SELECT c.id AS customer_id, at.address_type
    FROM customers c
    CROSS JOIN (VALUES ('billing'::address_type), ('shipping'::address_type)) AS at(address_type)
),
generated AS (
    SELECT
        pc.customer_id,
        pc.address_type,
        (floor(random() * 9000) + 100)::text || ' ' || pools.streets[1 + floor(random() * array_length(pools.streets, 1))::int] AS street_address,
        1 + floor(random() * pools.csz_count)::int AS csz_idx,
        pools.cities,
        pools.states,
        pools.zips
    FROM per_customer pc
    CROSS JOIN pools
)
INSERT INTO addresses (customer_id, address_type, street_address, city, state, zip_code, created_at)
SELECT
    customer_id,
    address_type,
    street_address,
    cities[csz_idx],
    states[csz_idx],
    zips[csz_idx],
    now() - (random() * interval '730 days')
FROM generated;
