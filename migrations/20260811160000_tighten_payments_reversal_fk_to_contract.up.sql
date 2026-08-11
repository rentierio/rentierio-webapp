-- A payment's reversal must point at a receipt on the SAME contract, not
-- just the same workspace. `payments_reverses_workspace_fkey` (from
-- 20260811120000_create_payments) only constrains
-- (reverses_payment_id, workspace_id) — the application path already
-- rejects a cross-contract reversal (db::payments::reverse matches on
-- contract_id itself), but the database allowed it. Tightening the
-- foreign key to include contract_id closes that gap at the schema level
-- too, the same defense-in-depth this codebase applies elsewhere.
ALTER TABLE payments
    ADD CONSTRAINT payments_id_contract_workspace_unique UNIQUE (id, contract_id, workspace_id);

ALTER TABLE payments DROP CONSTRAINT payments_reverses_workspace_fkey;

ALTER TABLE payments
    ADD CONSTRAINT payments_reverses_contract_workspace_fkey
    FOREIGN KEY (reverses_payment_id, contract_id, workspace_id)
    REFERENCES payments (id, contract_id, workspace_id);
