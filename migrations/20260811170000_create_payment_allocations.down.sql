ALTER TABLE payments
    ADD COLUMN covers_period_start DATE,
    ADD CONSTRAINT payments_covers_period_start_is_month_start CHECK (
        covers_period_start IS NULL OR EXTRACT(DAY FROM covers_period_start) = 1
    );

-- Best-effort, lossy restore: a payment whose amount was split across more
-- than one period (only possible via the allocation engine this migration
-- removes) has no single period_start to put back -- covers_period_start
-- stays NULL for those, same as any other structural-only down migration
-- in this repo.
UPDATE payments p
SET covers_period_start = (
    SELECT pa.period_start FROM payment_allocations pa WHERE pa.payment_id = p.id
)
WHERE (SELECT COUNT(*) FROM payment_allocations pa WHERE pa.payment_id = p.id) = 1;

DROP TABLE payment_allocations;
