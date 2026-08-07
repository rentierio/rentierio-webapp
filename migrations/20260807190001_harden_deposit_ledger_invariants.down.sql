ALTER TABLE deposit_transactions
    DROP CONSTRAINT deposit_transactions_reason_required,
    DROP CONSTRAINT deposit_transactions_legacy_relation_matches_kind,
    DROP CONSTRAINT deposit_transactions_legacy_related_contract_workspace_fkey,
    DROP CONSTRAINT deposit_transactions_reversal_matches_kind;

-- Restore the pre-hardening permissive rule while preserving any historical
-- correction relation when rolling this migration back.
UPDATE deposit_transactions
SET reverses_transaction_id = legacy_related_transaction_id
WHERE kind = 'correction' AND legacy_related_transaction_id IS NOT NULL;

ALTER TABLE deposit_transactions
    ADD CONSTRAINT deposit_transactions_reversal_matches_kind CHECK (
        (kind = 'reversal' AND reverses_transaction_id IS NOT NULL)
        OR kind != 'reversal'
    ),
    DROP COLUMN legacy_related_transaction_id;
