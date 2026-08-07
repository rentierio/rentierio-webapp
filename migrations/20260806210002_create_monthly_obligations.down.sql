DROP TABLE IF EXISTS monthly_obligations;
ALTER TABLE recurring_charges DROP CONSTRAINT IF EXISTS recurring_charges_id_workspace_id_unique;
