-- The one-off repair docs/runbooks/migrations.md gave for migration 0028. The
-- runbook moved to the maintainers' private records on 2026-12-03; the
-- integration suite runs this file against a database in the broken state.
--
-- A database that applied the original 0028 file holds this SHA-384:
--   f4d1a8e11606df3e3d0b3fb2a0a0483668b53813fb1baa6598ca3fdc2e105db162c4d43e8ea0e2790a4baecbce8ae252
-- A database built from the current file holds:
--   6eeb31eeaf5e8adfe033b01c9ae7a8c579e68e543fef93d8febd41d32f6234d02e8fb63f03cb2e4137e187f59007b5ec
-- Expect UPDATE 1.
UPDATE _sqlx_migrations
SET checksum = decode('6eeb31eeaf5e8adfe033b01c9ae7a8c579e68e543fef93d8febd41d32f6234d02e8fb63f03cb2e4137e187f59007b5ec', 'hex')
WHERE version = 28;
