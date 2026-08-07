-- This down migration preserves ledger rows. It deliberately restores a
-- permissive relation rule because standalone correction rows cannot be
-- faithfully converted back into the superseded "related correction" model.

ALTER TABLE deposit_transactions
    DROP CONSTRAINT deposit_transactions_reversal_contract_workspace_fkey,
    DROP CONSTRAINT deposit_transactions_reversal_matches_kind,
    DROP CONSTRAINT deposit_transactions_id_workspace_contract_unique;

ALTER TABLE deposit_transactions
    ADD CONSTRAINT deposit_transactions_related_workspace_fkey
        FOREIGN KEY (reverses_transaction_id, workspace_id)
        REFERENCES deposit_transactions (id, workspace_id),
    ADD CONSTRAINT deposit_transactions_relation_matches_kind CHECK (
        (kind = 'reversal' AND reverses_transaction_id IS NOT NULL)
        OR kind != 'reversal'
    );

ALTER TABLE deposit_transactions RENAME COLUMN reverses_transaction_id TO related_transaction_id;
ALTER TABLE deposit_transactions RENAME COLUMN reason TO note;
