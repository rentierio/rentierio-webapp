ALTER TABLE payment_allocations
    DROP CONSTRAINT payment_allocations_payment_period_unique;

ALTER TABLE payment_allocations
    DROP CONSTRAINT payment_allocations_payment_contract_workspace_fkey;

ALTER TABLE payment_allocations
    ADD CONSTRAINT payment_allocations_payment_contract_workspace_fkey
    FOREIGN KEY (payment_id, contract_id, workspace_id)
    REFERENCES payments (id, contract_id, workspace_id);
