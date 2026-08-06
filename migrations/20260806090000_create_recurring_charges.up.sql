-- Recurring charges: Phase 2, PR 2.1 (see .agents/roadmap.md). Each row is
-- one versioned, effective-dated charge term (rent, a utility/service
-- category, or a free-form "custom" category) linked to a rental contract.
-- Every row carries workspace_id and every query against this table must
-- constrain the active workspace, same as every other business table (see
-- .agents/architecture.md and CLAUDE.md).
--
-- See CLAUDE.md's "Recurring charges" section and domain::recurring_charge's
-- module doc comment for the single source of truth decided for base rent:
-- rental_contracts.monthly_rent_amount_minor stays the contractual rent as
-- agreed at signing, while the effective 'rent'-category row here becomes
-- the source of truth for what rent is actually due once one exists.
--
-- This migration deliberately does not add an overlap-prevention
-- constraint across versions of "the same charge" (same contract_id +
-- category + custom_label) — that invariant, and the repository that
-- actually creates and supersedes versions, are planned for the next PR
-- (.agents/roadmap.md's PR 2.2), which is also where this table gets its
-- first reader/writer.

CREATE TABLE recurring_charges (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    category TEXT NOT NULL CHECK (category IN (
        'rent', 'water', 'electricity', 'gas', 'heating', 'waste',
        'cleaning', 'common_area_electricity', 'internet', 'custom'
    )),
    -- Required if and only if category = 'custom' — every other category
    -- is already a stable, named concept and must not carry one (see
    -- domain::recurring_charge::validate_new_recurring_charge, which
    -- enforces the same rule before a row ever reaches this constraint).
    custom_label TEXT CHECK (custom_label IS NULL OR char_length(custom_label) BETWEEN 1 AND 100),
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code ~ '^[A-Z]{3}$'),
    valid_from DATE NOT NULL,
    -- Inclusive, like rental_contracts.ends_on. NULL means this version has
    -- no planned end yet.
    valid_to DATE,
    due_day INTEGER NOT NULL CHECK (due_day BETWEEN 1 AND 31),
    participates_in_settlement BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Composite FK: a charge's workspace must match its contract's
    -- workspace — the database-level backstop against attaching a charge
    -- to a contract from another workspace, mirroring
    -- rental_contracts_unit_id_workspace_id_fkey.
    CONSTRAINT recurring_charges_contract_id_workspace_id_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT recurring_charges_valid_to_not_before_valid_from
        CHECK (valid_to IS NULL OR valid_to >= valid_from),
    CONSTRAINT recurring_charges_custom_label_matches_category CHECK (
        (category = 'custom' AND custom_label IS NOT NULL)
        OR (category != 'custom' AND custom_label IS NULL)
    )
);

CREATE INDEX recurring_charges_workspace_id_idx ON recurring_charges (workspace_id);
CREATE INDEX recurring_charges_contract_id_idx ON recurring_charges (contract_id);
-- Supports "find the charge(s) of a given category on a contract", the
-- lookup the single-source-of-truth-for-rent rule needs once PR 2.2 adds a
-- reader.
CREATE INDEX recurring_charges_contract_id_category_idx ON recurring_charges (contract_id, category);
