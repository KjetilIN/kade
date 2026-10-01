-- Drop the generator-only schema so the database exposes only the clean
-- business schema, then refresh planner statistics for the freshly seeded
-- tables.
DROP SCHEMA _gen CASCADE;
ANALYZE;
