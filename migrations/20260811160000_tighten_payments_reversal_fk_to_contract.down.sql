ALTER TABLE payments DROP CONSTRAINT payments_reverses_contract_workspace_fkey;

ALTER TABLE payments
    ADD CONSTRAINT payments_reverses_workspace_fkey
    FOREIGN KEY (reverses_payment_id, workspace_id)
    REFERENCES payments (id, workspace_id);

ALTER TABLE payments DROP CONSTRAINT payments_id_contract_workspace_unique;
