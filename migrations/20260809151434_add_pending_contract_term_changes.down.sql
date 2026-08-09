ALTER TABLE rental_contracts
    DROP CONSTRAINT rental_contracts_pending_payment_due_day_consistent,
    DROP CONSTRAINT rental_contracts_pending_ends_on_consistent,
    DROP COLUMN pending_payment_due_day_proposed_at,
    DROP COLUMN pending_payment_due_day_note,
    DROP COLUMN pending_payment_due_day,
    DROP COLUMN pending_ends_on_proposed_at,
    DROP COLUMN pending_ends_on_note,
    DROP COLUMN pending_ends_on,
    DROP COLUMN pending_ends_on_is_set;

