-- Recurring-charge CRUD: Phase 2, PR 2.2 (see .agents/roadmap.md). Adds the
-- overlap-prevention invariant the previous migration deliberately
-- deferred: two versions of "the same charge definition" (same
-- contract_id, category, and custom_label) must never have overlapping
-- effective periods.
--
-- Mirrors rental_contracts_no_overlapping_occupancy's shape: an EXCLUDE
-- constraint over a daterange built from valid_from/valid_to, using
-- btree_gist for equality comparisons inside the GiST index (the extension
-- is already enabled by the people-and-rental-contracts migration).
--
-- custom_label is nullable (always NULL for every non-custom category).
-- PostgreSQL's `=` treats two NULLs as unrelated for exclusion-constraint
-- purposes, so comparing the raw column would let two 'water' charges (both
-- NULL custom_label) coexist with overlapping periods without ever being
-- checked against each other. COALESCE(lower(custom_label), '') normalizes
-- every "no label" charge to the same comparable value, so charges are
-- correctly grouped into "the same definition" by (contract_id, category,
-- label) — 'custom' charges with different labels remain independent
-- definitions, each versioned on its own. lower() also means two labels
-- differing only by case (e.g. 'Parking' and 'parking') are treated as the
-- same definition, not two independent ones that could double-charge the
-- same thing — the same case-insensitive comparison
-- units_property_id_active_name_normalized_unique already uses for
-- sibling unit names (custom_label is already required to be trimmed by
-- the recurring_charges_custom_label check constraint, so lower() alone
-- is enough here, without an extra btrim()).
--
-- No WHERE clause: unlike rental_contracts (whose 'cancelled' status never
-- occupies a unit), every recurring_charges row represents an actual
-- effective period — there is no non-effective row shape to exclude.
ALTER TABLE recurring_charges
    ADD CONSTRAINT recurring_charges_no_overlapping_effective_period
    EXCLUDE USING gist (
        contract_id WITH =,
        category WITH =,
        COALESCE(lower(custom_label), '') WITH =,
        daterange(valid_from, valid_to, '[]') WITH &&
    );
