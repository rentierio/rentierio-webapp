-- A signed rental contract's own rent, lease duration, and payment due day
-- can no longer change via a direct edit (see CLAUDE.md's "People and
-- rental contracts" section) — any change to what was agreed must instead
-- go through a future amendment (dodatek). Rent already has a proper
-- versioned mechanism (a `rent`-category recurring charge), so it needs no
-- new storage here. `ends_on`/`payment_due_day` have no such mechanism, so
-- each gets a single pending-proposal slot directly on the contract row —
-- not a history table, since a contract only ever has one live proposal per
-- field at a time (proposing a new one replaces the old one).
--
-- `pending_ends_on_is_set` is needed (unlike payment-due-day, which uses
-- plain IS NOT NULL as its own presence signal) because `pending_ends_on`
-- itself must stay meaningfully nullable to represent "propose making the
-- contract indefinite" — NULL there is a real proposed value, not "no
-- proposal", so presence needs its own explicit flag.
ALTER TABLE rental_contracts
    ADD COLUMN pending_ends_on_is_set BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN pending_ends_on DATE,
    ADD COLUMN pending_ends_on_note TEXT CHECK (pending_ends_on_note IS NULL OR char_length(pending_ends_on_note) BETWEEN 1 AND 2000),
    ADD COLUMN pending_ends_on_proposed_at TIMESTAMPTZ,
    ADD COLUMN pending_payment_due_day INTEGER CHECK (pending_payment_due_day IS NULL OR pending_payment_due_day BETWEEN 1 AND 31),
    ADD COLUMN pending_payment_due_day_note TEXT CHECK (pending_payment_due_day_note IS NULL OR char_length(pending_payment_due_day_note) BETWEEN 1 AND 2000),
    ADD COLUMN pending_payment_due_day_proposed_at TIMESTAMPTZ,
    ADD CONSTRAINT rental_contracts_pending_ends_on_consistent CHECK (
        (pending_ends_on_is_set = FALSE AND pending_ends_on_note IS NULL AND pending_ends_on_proposed_at IS NULL)
        OR (pending_ends_on_is_set = TRUE AND pending_ends_on_note IS NOT NULL AND pending_ends_on_proposed_at IS NOT NULL)
    ),
    ADD CONSTRAINT rental_contracts_pending_payment_due_day_consistent CHECK (
        (pending_payment_due_day IS NULL) = (pending_payment_due_day_note IS NULL)
        AND (pending_payment_due_day IS NULL) = (pending_payment_due_day_proposed_at IS NULL)
    );

