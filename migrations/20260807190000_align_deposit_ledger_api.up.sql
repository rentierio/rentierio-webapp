-- Align the originally introduced deposit ledger with the immutable API
-- contract consumed by Phase 4.2. The stored amount remains the signed
-- balance effect; the API derives display magnitudes from it.

ALTER TABLE deposit_transactions RENAME COLUMN related_transaction_id TO reverses_transaction_id;
ALTER TABLE deposit_transactions RENAME COLUMN note TO reason;

ALTER TABLE deposit_transactions
    DROP CONSTRAINT deposit_transactions_related_workspace_fkey,
    DROP CONSTRAINT deposit_transactions_relation_matches_kind;

ALTER TABLE deposit_transactions
    ADD CONSTRAINT deposit_transactions_id_workspace_contract_unique
        UNIQUE (id, workspace_id, contract_id),
    ADD CONSTRAINT deposit_transactions_reversal_contract_workspace_fkey
        FOREIGN KEY (reverses_transaction_id, workspace_id, contract_id)
        REFERENCES deposit_transactions (id, workspace_id, contract_id),
    ADD CONSTRAINT deposit_transactions_reversal_matches_kind CHECK (
        (kind = 'reversal' AND reverses_transaction_id IS NOT NULL)
        -- Existing corrections from the superseded draft may retain their
        -- historical link. Newly-created corrections never set it, and the
        -- API exposes this field only for actual reversals.
        OR kind != 'reversal'
    );
