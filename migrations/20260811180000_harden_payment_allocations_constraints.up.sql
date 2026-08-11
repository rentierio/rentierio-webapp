-- Two defense-in-depth gaps in 20260811170000_create_payment_allocations,
-- caught by review: the FK to payments had no ON DELETE action (every
-- other FK from a payments-adjacent table to its parent cascades), and
-- nothing stopped two allocation rows for the same (payment_id,
-- period_start) — unreachable via the application today (the allocation
-- algorithm and confirm_scheduled/reverse each write at most one row per
-- period per payment), but this codebase adds exactly this kind of
-- constraint even when currently unreachable.
ALTER TABLE payment_allocations
    DROP CONSTRAINT payment_allocations_payment_contract_workspace_fkey;

ALTER TABLE payment_allocations
    ADD CONSTRAINT payment_allocations_payment_contract_workspace_fkey
    FOREIGN KEY (payment_id, contract_id, workspace_id)
    REFERENCES payments (id, contract_id, workspace_id)
    ON DELETE CASCADE;

ALTER TABLE payment_allocations
    ADD CONSTRAINT payment_allocations_payment_period_unique UNIQUE (payment_id, period_start);
