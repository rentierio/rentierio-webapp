-- Monthly obligations: Phase 2, PR 2.4 (see .agents/roadmap.md). A monthly
-- obligation is a materialized, billable row: "for this contract, for
-- calendar month period_start, charge definition C (or the contract's own
-- rent, as a fallback for a gap no rent charge covers), the tenant owes
-- amount_minor due on due_on". Rows are (re)computed on demand by
-- db::monthly_obligations::generate_for_period, never inserted directly by
-- any other path — see domain::monthly_obligation's module doc comment for
-- the calculation rules (contract-bounded charge periods, calendar-day
-- proration, due-day clamping, per-gap rent fallback) that produce them.
--
-- recurring_charges did not previously need a (id, workspace_id)
-- uniqueness guarantee of its own (nothing referenced it). A
-- monthly_obligations(recurring_charge_id, workspace_id) composite FK
-- against it needs one now, for the same cross-workspace-attachment
-- protection every other composite FK in this codebase already has. Added
-- here rather than editing the already-committed recurring_charges
-- migration.
ALTER TABLE recurring_charges ADD CONSTRAINT recurring_charges_id_workspace_id_unique UNIQUE (id, workspace_id);

CREATE TABLE monthly_obligations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    -- NULL means this row is the contractual-rent fallback for a gap no
    -- rent-category charge covered (see domain::monthly_obligation's
    -- module doc comment) — every other column is still fully populated in
    -- that case, sourced from the contract's own terms instead of a charge
    -- version.
    recurring_charge_id UUID,
    category TEXT NOT NULL CHECK (category IN (
        'rent', 'water', 'electricity', 'gas', 'heating', 'waste',
        'cleaning', 'common_area_electricity', 'internet', 'custom'
    )),
    -- Same shape as recurring_charges.custom_label — required if and only
    -- if category = 'custom', already trimmed and non-blank. A fallback
    -- row is always category = 'rent', so it never carries one.
    custom_label TEXT CHECK (
        custom_label IS NULL
        OR (
            custom_label = btrim(custom_label, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(custom_label) BETWEEN 1 AND 100
        )
    ),
    -- The calendar month this obligation applies to, always the first of
    -- that month (domain::monthly_obligation::validate_period_start
    -- enforces this before generation ever runs).
    period_start DATE NOT NULL CHECK (EXTRACT(DAY FROM period_start) = 1),
    -- A prorated partial month can round to zero for a pathologically
    -- small charge amount (see domain::monthly_obligation::prorate) —
    -- allowed here, unlike recurring_charges.amount_minor, which is a
    -- user-entered term that must be strictly positive.
    amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0 AND amount_minor <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    due_on DATE NOT NULL,
    participates_in_settlement BOOLEAN NOT NULL,
    -- Whether this row reflects a partial-month proration rather than the
    -- charge's/contract's exact full-month amount — surfaced so a future
    -- reader (obligation list UI, settlements) never has to re-derive it
    -- from period_start/due_on.
    is_prorated BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT monthly_obligations_contract_id_workspace_id_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    -- A multi-column FK with any NULL column (recurring_charge_id, for a
    -- fallback row) is not checked at all, so this only ever constrains a
    -- charge-based row.
    CONSTRAINT monthly_obligations_recurring_charge_id_workspace_id_fkey
        FOREIGN KEY (recurring_charge_id, workspace_id)
        REFERENCES recurring_charges (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT monthly_obligations_custom_label_matches_category CHECK (
        (category = 'custom' AND custom_label IS NOT NULL)
        OR (category != 'custom' AND custom_label IS NULL)
    ),
    CONSTRAINT monthly_obligations_due_on_in_period_month CHECK (
        due_on >= period_start AND due_on < (period_start + INTERVAL '1 month')::date
    )
);

CREATE INDEX monthly_obligations_workspace_id_idx ON monthly_obligations (workspace_id);
CREATE INDEX monthly_obligations_contract_id_period_start_idx ON monthly_obligations (contract_id, period_start);

-- One row per real charge version per period — a safety net (generation's
-- own delete-then-insert transaction, see
-- db::monthly_obligations::generate_for_period, is what actually
-- guarantees this) against a future caller bug inserting a duplicate.
-- Deliberately not applied to fallback rows: a single month can need more
-- than one contractual-rent-fallback row (multiple separate gaps between
-- charge versions within the same month), so no (contract_id,
-- period_start) uniqueness constraint would fit them.
CREATE UNIQUE INDEX monthly_obligations_recurring_charge_id_period_start_unique
    ON monthly_obligations (recurring_charge_id, period_start)
    WHERE recurring_charge_id IS NOT NULL;
