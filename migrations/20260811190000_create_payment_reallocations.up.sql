-- Payment reallocation audit trail: Phase 3, PR 3.4 (see .agents/roadmap.md).
--
-- payment_allocations (PR 3.3) is a "current state" table: its rows get
-- silently deleted whenever the obligations they were computed from become
-- invalid, and the automatic oldest-due-first algorithm can pick a
-- distribution that isn't actually what happened. A landlord needs to move
-- an already-allocated payment's money to a different period than the
-- algorithm chose. payment_reallocations is the audit trail that
-- payment_allocations itself deliberately is not: one immutable row per
-- manual reallocation action, capturing why (reason) and exactly what
-- changed (payment_reallocation_entries' before/after snapshot).
CREATE TABLE payment_reallocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    -- Denormalized from the parent payment, mirroring payment_allocations'
    -- own denormalization of contract_id alongside workspace_id.
    contract_id UUID NOT NULL,
    payment_id UUID NOT NULL,
    -- Always required -- an audit trail with an optional reason would be
    -- an audit trail nobody has to actually use, the same rule
    -- adjustments.reason already establishes for this codebase.
    reason TEXT NOT NULL CHECK (
        reason = btrim(reason, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
        AND char_length(reason) BETWEEN 1 AND 2000
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT payment_reallocations_payment_contract_workspace_fkey
        FOREIGN KEY (payment_id, contract_id, workspace_id)
        REFERENCES payments (id, contract_id, workspace_id)
        ON DELETE CASCADE
);

CREATE INDEX payment_reallocations_payment_idx
    ON payment_reallocations (payment_id, created_at);

-- One reallocation's before/after snapshot, one row per (side, period). A
-- period only appears on a side if that side actually allocated a nonzero
-- amount to it -- a period the payment left untouched on both sides simply
-- has no row for it, the same "no zero-amount row" convention
-- payment_allocations itself already uses. Not denormalized with
-- workspace_id/contract_id: unlike payment_allocations, these rows are
-- never queried directly, only ever through their parent reallocation.
CREATE TABLE payment_reallocation_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    reallocation_id UUID NOT NULL REFERENCES payment_reallocations (id) ON DELETE CASCADE,
    side TEXT NOT NULL CHECK (side IN ('before', 'after')),
    period_start DATE NOT NULL CHECK (EXTRACT(DAY FROM period_start) = 1),
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 10000000000),
    CONSTRAINT payment_reallocation_entries_unique UNIQUE (reallocation_id, side, period_start)
);
