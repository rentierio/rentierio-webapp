-- Manual payment records: Phase 3, PR 3.1 (see .agents/roadmap.md).
-- A single ledger of money received against a rental contract, entirely
-- outside the recurring-charge/monthly-obligation/adjustment machinery —
-- allocating a payment against what's owed is a later, separate PR (3.3).
--
-- Append-only, mirroring deposit_transactions' reversal shape: a mistaken
-- receipt is never edited or deleted, only reversed by a second row with
-- the exact opposite amount, linked back via reverses_payment_id. Unlike
-- deposit_transactions there is no running "held balance" invariant to
-- protect (a payment is a plain fact, not money still held), so there is
-- no increase/return/deduction/correction kind here — only 'receipt' and
-- 'reversal'.
CREATE TABLE payments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('receipt', 'reversal')),
    -- Signed effect on the contract's received total: positive for a
    -- receipt, negative (the exact opposite of the reversed receipt's own
    -- amount) for a reversal — the same sign convention
    -- deposit_transactions uses, so summing every row for a contract
    -- already nets out a reversed receipt's contribution without first
    -- filtering it out.
    amount_minor BIGINT NOT NULL CHECK (
        amount_minor != 0 AND amount_minor BETWEEN -10000000000 AND 10000000000
    ),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    -- The date this record's kind refers to: when the money was received
    -- for a receipt, or when the reversal itself was recorded for a
    -- reversal — the same generic reuse deposit_transactions.occurred_on
    -- makes across all of its kinds.
    received_on DATE NOT NULL,
    -- How the money was received. Only meaningful for a receipt; a
    -- reversal doesn't describe a new money movement of its own.
    method TEXT CHECK (method IS NULL OR method IN ('bank_transfer', 'cash', 'card', 'other')),
    -- Free-text bank reference/variable symbol, for the future matching
    -- workflow (PR 3.7) to key off of. Always optional.
    reference TEXT CHECK (
        reference IS NULL OR (
            reference = btrim(reference, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(reference) BETWEEN 1 AND 200
        )
    ),
    -- Always 'manual' today, from this slice's manual-entry endpoint. A
    -- future bank-statement-import PR (roadmap Phase 3, PR 3.6/3.7) adds a
    -- 'bank_import' value once staged import candidates land — do not add
    -- it ahead of that PR actually needing it.
    source TEXT NOT NULL CHECK (source IN ('manual')),
    -- Free-text note for a receipt; doubles as the required reason for a
    -- reversal (see payments_note_required_for_reversal below) rather than
    -- adding a second, single-purpose reason column.
    note TEXT CHECK (
        note IS NULL OR (
            note = btrim(note, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(note) BETWEEN 1 AND 2000
        )
    ),
    reverses_payment_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT payments_contract_workspace_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT payments_id_workspace_unique UNIQUE (id, workspace_id),
    CONSTRAINT payments_reverses_workspace_fkey
        FOREIGN KEY (reverses_payment_id, workspace_id)
        REFERENCES payments (id, workspace_id),
    CONSTRAINT payments_kind_sign CHECK (
        (kind = 'receipt' AND amount_minor > 0)
        OR (kind = 'reversal' AND amount_minor < 0)
    ),
    CONSTRAINT payments_relation_matches_kind CHECK (
        (kind = 'reversal' AND reverses_payment_id IS NOT NULL)
        OR (kind = 'receipt' AND reverses_payment_id IS NULL)
    ),
    CONSTRAINT payments_not_self_reversed CHECK (reverses_payment_id IS DISTINCT FROM id),
    CONSTRAINT payments_method_matches_kind CHECK (
        (kind = 'receipt' AND method IS NOT NULL) OR (kind = 'reversal' AND method IS NULL)
    ),
    CONSTRAINT payments_note_required_for_reversal CHECK (kind != 'reversal' OR note IS NOT NULL)
);

CREATE INDEX payments_workspace_contract_received_idx
    ON payments (workspace_id, contract_id, received_on, created_at);
-- At most one reversal per original payment — mirrors
-- deposit_transactions_one_reversal_per_transaction.
CREATE UNIQUE INDEX payments_one_reversal_per_payment
    ON payments (reverses_payment_id)
    WHERE kind = 'reversal';
