-- Products: ~5,000 rows. Price is drawn from the product's own category price
-- range (from _gen.category_price_range) so a book is never priced like a
-- laptop. Names are assembled from a generic adjective pool plus a
-- category-appropriate noun pool, so a "Wireless" adjective never lands on a
-- Grocery item.
--
-- Every random pick below is done by computing an index as a plain
-- SELECT-list expression over a real, per-row-varying FROM clause, then
-- reusing that index via a column reference downstream. Do NOT pick a
-- random row via "JOIN t ON t.col = <random expr>" or an uncorrelated
-- "JOIN LATERAL (... ORDER BY random() LIMIT 1) ON true" -- the planner can
-- evaluate those once and reuse the same single result for every output
-- row instead of varying per row.
WITH noun_pool (category_name, noun) AS (
    VALUES
        ('Electronics', 'Speaker'), ('Electronics', 'Headphones'), ('Electronics', 'Charger'),
        ('Electronics', 'Monitor'), ('Electronics', 'Keyboard'), ('Electronics', 'Webcam'),
        ('Books', 'Novel'), ('Books', 'Cookbook'), ('Books', 'Journal'),
        ('Books', 'Biography'), ('Books', 'Guidebook'),
        ('Clothing', 'Jacket'), ('Clothing', 'T-Shirt'), ('Clothing', 'Jeans'),
        ('Clothing', 'Sweater'), ('Clothing', 'Hoodie'),
        ('Home & Kitchen', 'Blender'), ('Home & Kitchen', 'Cookware Set'), ('Home & Kitchen', 'Toaster'),
        ('Home & Kitchen', 'Cutting Board'), ('Home & Kitchen', 'Kettle'),
        ('Toys & Games', 'Puzzle'), ('Toys & Games', 'Board Game'), ('Toys & Games', 'Action Figure'),
        ('Toys & Games', 'Building Blocks'),
        ('Sports & Outdoors', 'Tent'), ('Sports & Outdoors', 'Backpack'), ('Sports & Outdoors', 'Yoga Mat'),
        ('Sports & Outdoors', 'Water Bottle'), ('Sports & Outdoors', 'Bicycle Helmet'),
        ('Beauty & Personal Care', 'Shampoo'), ('Beauty & Personal Care', 'Moisturizer'), ('Beauty & Personal Care', 'Lipstick'),
        ('Beauty & Personal Care', 'Hair Dryer'),
        ('Grocery', 'Coffee Beans'), ('Grocery', 'Pasta'), ('Grocery', 'Olive Oil'),
        ('Grocery', 'Granola'), ('Grocery', 'Tea'),
        ('Jewelry', 'Necklace'), ('Jewelry', 'Ring'), ('Jewelry', 'Bracelet'), ('Jewelry', 'Earrings'),
        ('Automotive', 'Floor Mat'), ('Automotive', 'Car Charger'), ('Automotive', 'Seat Cover'),
        ('Automotive', 'Tool Kit'),
        ('Office Supplies', 'Notebook'), ('Office Supplies', 'Desk Organizer'), ('Office Supplies', 'Pen Set'),
        ('Office Supplies', 'Stapler'),
        ('Pet Supplies', 'Dog Bed'), ('Pet Supplies', 'Cat Tower'), ('Pet Supplies', 'Leash'),
        ('Pet Supplies', 'Pet Carrier'),
        ('Health & Household', 'Vitamins'), ('Health & Household', 'First Aid Kit'), ('Health & Household', 'Thermometer'),
        ('Health & Household', 'Air Purifier'),
        ('Furniture', 'Bookshelf'), ('Furniture', 'Office Chair'), ('Furniture', 'Coffee Table'),
        ('Furniture', 'Dresser')
),
noun_arrays AS (
    SELECT category_name, array_agg(noun) AS nouns
    FROM noun_pool
    GROUP BY category_name
),
adjectives (adjective) AS (
    VALUES ('Premium'), ('Deluxe'), ('Classic'), ('Compact'), ('Portable'),
        ('Wireless'), ('Ergonomic'), ('Rustic'), ('Modern'), ('Handcrafted'),
        ('Professional'), ('Essential'), ('Everyday'), ('Signature'), ('Standard')
),
pools AS (
    SELECT
        (SELECT array_agg(adjective) FROM adjectives) AS adjectives,
        (SELECT array_agg(id) FROM categories) AS category_ids,
        (SELECT array_agg(name) FROM categories) AS category_names,
        (SELECT count(*) FROM categories) AS category_count,
        (SELECT array_agg(id) FROM suppliers) AS supplier_ids,
        (SELECT count(*) FROM suppliers) AS supplier_count
),
idx_stage AS (
    SELECT
        gs AS seq,
        1 + floor(random() * pools.category_count)::int AS cat_idx,
        1 + floor(random() * pools.supplier_count)::int AS supplier_idx,
        pools.adjectives[1 + floor(random() * array_length(pools.adjectives, 1))::int] AS adjective
    FROM generate_series(1, 5000) gs
    CROSS JOIN pools
),
generated AS (
    SELECT
        s.seq,
        pools.category_ids[s.cat_idx] AS category_id,
        pools.category_names[s.cat_idx] AS category_name,
        pools.supplier_ids[s.supplier_idx] AS supplier_id,
        s.adjective
    FROM idx_stage s
    CROSS JOIN pools
),
priced AS (
    SELECT g.*, cpr.min_price, cpr.max_price
    FROM generated g
    JOIN _gen.category_price_range cpr ON cpr.category_name = g.category_name
),
with_noun AS (
    SELECT p.*, na.nouns[1 + floor(random() * array_length(na.nouns, 1))::int] AS noun
    FROM priced p
    JOIN noun_arrays na ON na.category_name = p.category_name
)
INSERT INTO products (category_id, supplier_id, sku, name, description, price, created_at)
SELECT
    category_id,
    supplier_id,
    upper(left(regexp_replace(category_name, '[^A-Za-z]', '', 'g'), 3)) || '-' || lpad(seq::text, 6, '0'),
    adjective || ' ' || noun,
    adjective || ' ' || noun || ' from a trusted supplier.',
    round((min_price + random() * (max_price - min_price))::numeric, 2),
    now() - (random() * interval '730 days')
FROM with_noun;
