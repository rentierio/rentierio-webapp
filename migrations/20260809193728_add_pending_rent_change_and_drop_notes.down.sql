-- Reverting to the note-required model can't represent a live proposal
-- that has no note (removing that requirement is exactly what this
-- migration's own up-script did) — clear any such live proposal rather
-- than inventing a placeholder note text that would misrepresent what a
-- landlord actually entered. This must run before the CHECK constraints
-- below are re-added, or an existing note-free proposal would violate
-- them immediately and abort the whole revert.
UPDATE rental_contracts SET
    pending_ends_on_is_set = FALSE,
    pending_ends_on = NULL,
    pending_ends_on_proposed_at = NULL
WHERE pending_ends_on_is_set = TRUE;

UPDATE rental_contracts SET
    pending_payment_due_day = NULL,
    pending_payment_due_day_proposed_at = NULL
WHERE pending_payment_due_day IS NOT NULL;

ALTER TABLE rental_contracts
    DROP CONSTRAINT rental_contracts_pending_monthly_rent_amount_minor_consistent,
    DROP CONSTRAINT rental_contracts_pending_payment_due_day_consistent,
    DROP CONSTRAINT rental_contracts_pending_ends_on_consistent,
    DROP COLUMN pending_monthly_rent_amount_minor_proposed_at,
    DROP COLUMN pending_monthly_rent_amount_minor,
    ADD COLUMN pending_payment_due_day_note TEXT
        CHECK (pending_payment_due_day_note IS NULL OR char_length(pending_payment_due_day_note) BETWEEN 1 AND 2000),
    ADD COLUMN pending_ends_on_note TEXT
        CHECK (pending_ends_on_note IS NULL OR char_length(pending_ends_on_note) BETWEEN 1 AND 2000),
    ADD CONSTRAINT rental_contracts_pending_ends_on_consistent CHECK (
        (pending_ends_on_is_set = FALSE AND pending_ends_on_note IS NULL AND pending_ends_on_proposed_at IS NULL)
        OR (pending_ends_on_is_set = TRUE AND pending_ends_on_note IS NOT NULL AND pending_ends_on_proposed_at IS NOT NULL)
    ),
    ADD CONSTRAINT rental_contracts_pending_payment_due_day_consistent CHECK (
        (pending_payment_due_day IS NULL) = (pending_payment_due_day_note IS NULL)
        AND (pending_payment_due_day IS NULL) = (pending_payment_due_day_proposed_at IS NULL)
    );

