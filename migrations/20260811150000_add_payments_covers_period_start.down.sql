ALTER TABLE payments
    DROP CONSTRAINT IF EXISTS payments_covers_period_start_is_month_start,
    DROP COLUMN IF EXISTS covers_period_start;
