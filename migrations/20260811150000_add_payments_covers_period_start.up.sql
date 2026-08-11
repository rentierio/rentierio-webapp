-- Links a receipt (or its reversal) to the calendar month it confirms from
-- the automatically-generated payment schedule (Phase 3, PR 3.3-lite,
-- pulled forward from the roadmap by explicit request). NULL means an
-- ad-hoc payment recorded outside the schedule via the ordinary manual
-- entry endpoint — the only way this column is ever set is the dedicated
-- schedule-confirmation action, never the general POST /payments body.
--
-- A reversal of a schedule-confirming receipt always copies the same
-- value onto its own row: the "amount paid for this period" sum
-- (SUM(amount_minor) WHERE covers_period_start = X) already nets a
-- reversed receipt's contribution back out this way, the same trick the
-- rest of this table's signed-amount design relies on — without the
-- copy, reversing a confirmed month would leave it looking still paid.
ALTER TABLE payments
    ADD COLUMN covers_period_start DATE,
    ADD CONSTRAINT payments_covers_period_start_is_month_start CHECK (
        covers_period_start IS NULL OR EXTRACT(DAY FROM covers_period_start) = 1
    );

CREATE INDEX payments_workspace_contract_covers_period_idx
    ON payments (workspace_id, contract_id, covers_period_start)
    WHERE covers_period_start IS NOT NULL;
