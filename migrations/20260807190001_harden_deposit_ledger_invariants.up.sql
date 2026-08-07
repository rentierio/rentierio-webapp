-- Preserve the historical correction link outside the public reversal field,
-- then make the new ledger shape enforceable directly in the database.
ALTER TABLE deposit_transactions
    ADD COLUMN legacy_related_transaction_id UUID;

UPDATE deposit_transactions
SET legacy_related_transaction_id = reverses_transaction_id,
    reverses_transaction_id = NULL
WHERE kind = 'correction' AND reverses_transaction_id IS NOT NULL;

ALTER TABLE deposit_transactions
    ADD CONSTRAINT deposit_transactions_legacy_related_contract_workspace_fkey
        FOREIGN KEY (legacy_related_transaction_id, workspace_id, contract_id)
        REFERENCES deposit_transactions (id, workspace_id, contract_id),
    ADD CONSTRAINT deposit_transactions_legacy_relation_matches_kind CHECK (
        legacy_related_transaction_id IS NULL OR kind = 'correction'
    ),
    DROP CONSTRAINT deposit_transactions_reversal_matches_kind,
    ADD CONSTRAINT deposit_transactions_reversal_matches_kind CHECK (
        (kind = 'reversal' AND reverses_transaction_id IS NOT NULL)
        OR (kind != 'reversal' AND reverses_transaction_id IS NULL)
    );

-- Prior versions permitted a missing reason. Retain those rows with an
-- explicit, truthful marker, then require reasons for every new movement
-- kind for which the API requires one.
UPDATE deposit_transactions
SET reason = 'Historical transaction without a recorded reason.'
WHERE kind IN ('deduction', 'correction', 'reversal') AND reason IS NULL;

ALTER TABLE deposit_transactions
    ADD CONSTRAINT deposit_transactions_reason_required CHECK (
        kind NOT IN ('deduction', 'correction', 'reversal') OR reason IS NOT NULL
    );
