-- One-off contract adjustments: Phase 2, PR 2.5 (see .agents/roadmap.md).
-- A manual, one-time debit (tenant owes more) or credit (tenant owes
-- less) against a contract's expected totals, outside the
-- recurring-charge/obligation machinery entirely — e.g. a one-off late
-- fee, or a goodwill credit. Append-only: there is no UPDATE or DELETE
-- path, and no reversal/correction kind like deposit_transactions has —
-- a mistake is corrected by adding a new, opposite adjustment with a
-- reason explaining the correction (see domain::adjustment's module doc
-- comment for why this is deliberately simpler than the deposit ledger).
CREATE TABLE adjustments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('debit', 'credit')),
    -- Always a positive magnitude; kind carries the sign's meaning (a
    -- debit increases what's owed, a credit decreases it) rather than
    -- overloading the column's own sign like deposit_transactions does,
    -- since there is no derived-from-target reversal case here that
    -- needs a signed value.
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    -- The date this adjustment counts toward for "expected totals by
    -- month"/"as of a date" purposes — not necessarily today, since a
    -- landlord may record a late fee for a date in the past.
    effective_on DATE NOT NULL,
    -- Always required (unlike deposit_transactions.reason, which is only
    -- required for a subset of kinds) — "auditable" per the roadmap
    -- means every adjustment must explain itself.
    reason TEXT NOT NULL CHECK (
        reason = btrim(reason, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
        AND char_length(reason) BETWEEN 1 AND 2000
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT adjustments_contract_id_workspace_id_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE
);

CREATE INDEX adjustments_workspace_id_idx ON adjustments (workspace_id);
CREATE INDEX adjustments_contract_id_effective_on_idx ON adjustments (contract_id, effective_on);
