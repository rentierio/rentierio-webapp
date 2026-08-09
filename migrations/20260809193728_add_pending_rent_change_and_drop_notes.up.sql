-- Two follow-ups to the pending contract-term-change mechanism added in
-- 20260809151434_add_pending_contract_term_changes:
--
-- 1. A required note turned out to be unwanted friction — the landlord
--    doesn't want to type one just to propose a change. Drop
--    pending_ends_on_note/pending_payment_due_day_note entirely rather than
--    just making them optional-but-present: an always-empty column is dead
--    weight, and CLAUDE.md's own "no speculative fields" rule applies just
--    as much to a field nobody will ever fill in as to one that was never
--    built.
-- 2. `monthlyRentAmountMinor` gets the same pending-proposal treatment as
--    `endsOn`/`paymentDueDay` — a third, independent single-slot field.
--    This is deliberately unrelated to the existing `rent`-category
--    recurring charge (which remains the sole mechanism actually pricing
--    what's billed): this slot only ever records a landlord's declared
--    intent for the next amendment, exactly like the other two, and never
--    feeds into billing on its own.
ALTER TABLE rental_contracts
    DROP CONSTRAINT rental_contracts_pending_ends_on_consistent,
    DROP CONSTRAINT rental_contracts_pending_payment_due_day_consistent,
    DROP COLUMN pending_ends_on_note,
    DROP COLUMN pending_payment_due_day_note,
    ADD COLUMN pending_monthly_rent_amount_minor BIGINT
        CHECK (pending_monthly_rent_amount_minor IS NULL
            OR (pending_monthly_rent_amount_minor > 0 AND pending_monthly_rent_amount_minor <= 10000000000)),
    ADD COLUMN pending_monthly_rent_amount_minor_proposed_at TIMESTAMPTZ,
    ADD CONSTRAINT rental_contracts_pending_ends_on_consistent CHECK (
        (pending_ends_on_is_set = FALSE AND pending_ends_on_proposed_at IS NULL)
        OR (pending_ends_on_is_set = TRUE AND pending_ends_on_proposed_at IS NOT NULL)
    ),
    ADD CONSTRAINT rental_contracts_pending_payment_due_day_consistent CHECK (
        (pending_payment_due_day IS NULL) = (pending_payment_due_day_proposed_at IS NULL)
    ),
    ADD CONSTRAINT rental_contracts_pending_monthly_rent_amount_minor_consistent CHECK (
        (pending_monthly_rent_amount_minor IS NULL) = (pending_monthly_rent_amount_minor_proposed_at IS NULL)
    );

