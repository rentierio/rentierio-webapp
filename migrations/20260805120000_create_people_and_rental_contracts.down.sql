DROP TABLE IF EXISTS rental_contract_parties;
DROP TABLE IF EXISTS rental_contracts;
DROP TABLE IF EXISTS persons;

ALTER TABLE units DROP CONSTRAINT IF EXISTS units_id_workspace_id_unique;

-- Deliberately not dropping the btree_gist extension: it is a
-- database-wide (not schema-scoped) resource, and another migration or
-- manual database object could have started depending on it since it was
-- created. Dropping a shared extension in a down-migration is an unsafe
-- default; if it ever needs removing, that should be its own explicit,
-- reviewed migration after confirming nothing else uses it.
