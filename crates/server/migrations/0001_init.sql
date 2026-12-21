-- Cratearr initial migration (M0).
-- Intentionally empty: tables arrive with the milestones that need them
-- (docs/04-data-model.md, docs/06-roadmap.md). This file exists so the embedded
-- migrator, the _sqlx_migrations table, and WAL setup are exercised from day one.
SELECT 1;
