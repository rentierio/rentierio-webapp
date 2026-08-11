-- Payment allocation engine: Phase 3, PR 3.3 (see .agents/roadmap.md).
--
-- Replaces the single-column payments.covers_period_start (added in
-- 20260811150000, only ever one payment -> one period) with a proper
-- many-to-many allocation table: a payment's amount can now be split
-- across multiple calendar-month periods (oldest-due-first spillover for
-- an ad-hoc receipt that overpays the period it started against), and a
-- single period can be covered by more than one payment (already true in
-- practice, now formalized as multiple allocation rows).
--
-- Every allocation row's amount_minor carries the same sign as its parent
-- payment's own contribution: positive for a receipt's allocation,
-- negative for a reversal's (see db::payments::reverse) -- summing
-- allocations for a period nets a reversed receipt's contribution to zero
-- without a separate filtering step, the same trick payments.amount_minor
-- itself already uses.
CREATE TABLE payment_allocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    -- Denormalized from the parent payment (rather than joined through it
    -- on every read) so the payment-schedule aggregation can group
    -- directly on (workspace_id, contract_id, period_start) -- the same
    -- reasoning payments/monthly_obligations/recurring_charges all
    -- already denormalize contract_id alongside workspace_id for.
    contract_id UUID NOT NULL,
    payment_id UUID NOT NULL,
    period_start DATE NOT NULL,
    amount_minor BIGINT NOT NULL CHECK (
        amount_minor != 0 AND amount_minor BETWEEN -10000000000 AND 10000000000
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT payment_allocations_payment_contract_workspace_fkey
        FOREIGN KEY (payment_id, contract_id, workspace_id)
        REFERENCES payments (id, contract_id, workspace_id),
    CONSTRAINT payment_allocations_period_start_is_month_start CHECK (
        EXTRACT(DAY FROM period_start) = 1
    )
);

CREATE INDEX payment_allocations_workspace_contract_period_idx
    ON payment_allocations (workspace_id, contract_id, period_start);
CREATE INDEX payment_allocations_payment_idx
    ON payment_allocations (payment_id);

-- Backfill: covers_period_start already meant "this whole payment's
-- amount applies to this one period", which is exactly one allocation row
-- with the payment's own amount_minor.
INSERT INTO payment_allocations (workspace_id, contract_id, payment_id, period_start, amount_minor)
SELECT workspace_id, contract_id, id, covers_period_start, amount_minor
FROM payments
WHERE covers_period_start IS NOT NULL;

ALTER TABLE payments
    DROP CONSTRAINT payments_covers_period_start_is_month_start,
    DROP COLUMN covers_period_start;
