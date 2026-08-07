DROP INDEX deposit_transactions_closing_idx;
DROP INDEX deposit_closings_workspace_contract_occurred_idx;

ALTER TABLE deposit_transactions
    DROP CONSTRAINT deposit_transactions_closing_contract_workspace_fkey,
    DROP COLUMN closing_id;

DROP TABLE deposit_closings;
