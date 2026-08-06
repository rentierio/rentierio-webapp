-- Immutable security-deposit ledger. The required contractual amount remains
-- rental_contracts.required_deposit_amount_minor; this table records only
-- actual movements of money held.
CREATE TABLE deposit_transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN (
        'receipt', 'increase', 'partial_return', 'final_return', 'deduction',
        'reversal', 'correction'
    )),
    -- Signed effect on actual money held.
    amount_minor BIGINT NOT NULL CHECK (
        amount_minor != 0
        AND amount_minor BETWEEN -10000000000 AND 10000000000
    ),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    occurred_on DATE NOT NULL,
    related_transaction_id UUID,
    note TEXT CHECK (
        note IS NULL OR (
            note = btrim(note, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(note) BETWEEN 1 AND 2000
        )
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT deposit_transactions_contract_workspace_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT deposit_transactions_related_workspace_fkey
        FOREIGN KEY (related_transaction_id, workspace_id)
        REFERENCES deposit_transactions (id, workspace_id),
    CONSTRAINT deposit_transactions_id_workspace_unique UNIQUE (id, workspace_id),
    CONSTRAINT deposit_transactions_kind_sign CHECK (
        (kind IN ('receipt', 'increase') AND amount_minor > 0)
        OR (kind IN ('partial_return', 'final_return', 'deduction') AND amount_minor < 0)
        OR kind IN ('reversal', 'correction')
    ),
    CONSTRAINT deposit_transactions_relation_matches_kind CHECK (
        (kind IN ('reversal', 'correction') AND related_transaction_id IS NOT NULL)
        OR (kind NOT IN ('reversal', 'correction') AND related_transaction_id IS NULL)
    ),
    CONSTRAINT deposit_transactions_not_self_related CHECK (related_transaction_id IS DISTINCT FROM id)
);

CREATE INDEX deposit_transactions_workspace_contract_occurred_idx
    ON deposit_transactions (workspace_id, contract_id, occurred_on, created_at);
CREATE UNIQUE INDEX deposit_transactions_one_reversal_per_transaction
    ON deposit_transactions (related_transaction_id)
    WHERE kind = 'reversal';
