-- Product reviews: restricted to (customer, product) pairs that actually
-- came from a shipped/delivered order item, with ~30% review coverage and a
-- rating distribution skewed positive (as is typical for real review data).
-- The rating is drawn once into r_rating and compared via cumulative
-- thresholds, rather than re-rolling random() per CASE branch, so the
-- percentages below reflect the actual resulting distribution.
--
-- Phrases are picked via array indexing (a plain SELECT-list expression
-- over the real per-row FROM below) joined deterministically on sentiment,
-- not an uncorrelated LATERAL subquery, which the planner could evaluate
-- once and reuse for every review instead of varying per row.
WITH eligible AS (
    SELECT DISTINCT ON (o.customer_id, oi.product_id)
        o.customer_id, oi.product_id, o.created_at
    FROM order_items oi
    JOIN orders o ON o.id = oi.order_id
    WHERE o.status IN ('shipped', 'delivered')
    ORDER BY o.customer_id, oi.product_id, random()
),
rated AS (
    SELECT *, random() AS r_rating
    FROM eligible
    WHERE random() < 0.30
),
final AS (
    SELECT
        *,
        CASE
            WHEN r_rating < 0.55 THEN 5
            WHEN r_rating < 0.80 THEN 4
            WHEN r_rating < 0.92 THEN 3
            WHEN r_rating < 0.97 THEN 2
            ELSE 1
        END AS rating
    FROM rated
),
sentiment_final AS (
    SELECT
        *,
        CASE WHEN rating >= 4 THEN 'positive' WHEN rating = 3 THEN 'neutral' ELSE 'negative' END AS sentiment
    FROM final
),
phrase_arrays AS (
    SELECT sentiment, array_agg(phrase) AS phrases
    FROM _gen.review_phrases
    GROUP BY sentiment
)
INSERT INTO product_reviews (customer_id, product_id, rating, review_text, created_at)
SELECT
    sf.customer_id,
    sf.product_id,
    sf.rating,
    pa.phrases[1 + floor(random() * array_length(pa.phrases, 1))::int] || ' ' || pa.phrases[1 + floor(random() * array_length(pa.phrases, 1))::int],
    sf.created_at + random() * interval '30 days'
FROM sentiment_final sf
JOIN phrase_arrays pa ON pa.sentiment = sf.sentiment;
