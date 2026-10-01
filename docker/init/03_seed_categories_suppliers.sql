-- Categories: names must match _gen.category_price_range from 02_generator_pools.sql.
INSERT INTO categories (name, description) VALUES
    ('Electronics', 'Gadgets, devices, and accessories'),
    ('Books', 'Fiction, non-fiction, and reference titles'),
    ('Clothing', 'Apparel for everyday wear'),
    ('Home & Kitchen', 'Appliances and household essentials'),
    ('Toys & Games', 'Toys, games, and puzzles for all ages'),
    ('Sports & Outdoors', 'Equipment and gear for sports and outdoor activities'),
    ('Beauty & Personal Care', 'Cosmetics, skincare, and grooming products'),
    ('Grocery', 'Everyday food and pantry staples'),
    ('Jewelry', 'Rings, necklaces, and other fine accessories'),
    ('Automotive', 'Parts and accessories for vehicles'),
    ('Office Supplies', 'Stationery and workplace essentials'),
    ('Pet Supplies', 'Food, toys, and accessories for pets'),
    ('Health & Household', 'Wellness and household care products'),
    ('Furniture', 'Furniture for home and office');

-- Suppliers: company-style names assembled from the last-name pool plus a
-- business-entity suffix, with a city/state drawn from the same shared-index
-- lookup used for customer addresses.
WITH pools AS (
    SELECT
        (SELECT array_agg(name) FROM _gen.last_names) AS last_names,
        (SELECT array_agg(city) FROM _gen.city_state_zip) AS cities,
        (SELECT array_agg(state) FROM _gen.city_state_zip) AS states,
        (SELECT count(*) FROM _gen.city_state_zip) AS csz_count,
        (ARRAY['Supply Co.', 'Industries', 'Wholesale', 'Distribution', 'Trading Co.', 'Group'])
            AS suffixes
),
generated AS (
    SELECT
        gs AS seq,
        pools.last_names[1 + floor(random() * array_length(pools.last_names, 1))::int] AS surname,
        pools.suffixes[1 + floor(random() * array_length(pools.suffixes, 1))::int] AS suffix,
        1 + floor(random() * pools.csz_count)::int AS csz_idx,
        pools.cities,
        pools.states
    FROM generate_series(1, 80) gs, pools
)
INSERT INTO suppliers (name, contact_email, phone, city, state, created_at)
SELECT
    surname || ' ' || suffix,
    lower(replace(surname, ' ', '')) || '.supplier' || seq || '@example.com',
    '(555) ' || lpad((floor(random() * 900) + 100)::text, 3, '0') || '-' || lpad((floor(random() * 9000) + 1000)::text, 4, '0'),
    cities[csz_idx],
    states[csz_idx],
    now() - (random() * interval '1460 days')
FROM generated;
