-- Bank statement import staging: Phase 3, PR 3.6 (see .agents/roadmap.md).
-- Parses an uploaded bank statement file (ABO or Fio banka CSV) into
-- staged payment candidates. Deliberately workspace-scoped, not
-- contract-scoped: a single bank account collects rent from every
-- tenant at once, and matching a candidate to a specific contract is a
-- separate, later PR (3.7) — this slice never mutates `payments` or
-- `payment_allocations` at all; staying staged data is the entire point.
CREATE TABLE bank_statement_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    format TEXT NOT NULL CHECK (format IN ('abo', 'fio_csv')),
    file_name TEXT NOT NULL CHECK (
        file_name = btrim(file_name, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
        AND char_length(file_name) BETWEEN 1 AND 255
    ),
    -- Every line the parser recognized as a real transaction record,
    -- before splitting into staged/duplicate/skipped below — a plain
    -- audit figure, never re-derived from the two counts that follow.
    parsed_line_count INTEGER NOT NULL CHECK (parsed_line_count >= 0),
    -- Newly inserted into staged_payment_candidates by this import.
    staged_count INTEGER NOT NULL CHECK (staged_count >= 0),
    -- Recognized as a transaction, but already staged by an earlier
    -- import (same source_identifier) — not inserted again.
    duplicate_count INTEGER NOT NULL CHECK (duplicate_count >= 0),
    -- Recognized as a transaction but deliberately not staged (e.g. an
    -- outgoing/debit line — see domain::bank_statement_import's module
    -- doc comment for why only incoming money becomes a candidate).
    skipped_count INTEGER NOT NULL CHECK (skipped_count >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT bank_statement_imports_id_workspace_unique UNIQUE (id, workspace_id),
    CONSTRAINT bank_statement_imports_counts_add_up
        CHECK (parsed_line_count = staged_count + duplicate_count + skipped_count)
);

CREATE INDEX bank_statement_imports_workspace_created_idx
    ON bank_statement_imports (workspace_id, created_at);

-- A candidate payment recognized in an import, not yet matched to any
-- contract and never converted into a `payments` row by this slice (see
-- this table's own module doc comment above). Deliberately not linked to
-- payments/rental_contracts at all — PR 3.7's matching workflow is what
-- adds that link, once it exists.
CREATE TABLE staged_payment_candidates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    import_id UUID NOT NULL,
    -- Always positive: only incoming money is ever staged as a payment
    -- candidate (an outgoing/debit statement line is counted in
    -- bank_statement_imports.skipped_count instead, never staged).
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0 AND amount_minor <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code IN ('CZK', 'EUR', 'USD')),
    received_on DATE NOT NULL,
    counterparty_account TEXT CHECK (
        counterparty_account IS NULL OR (
            counterparty_account = btrim(counterparty_account, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(counterparty_account) BETWEEN 1 AND 50
        )
    ),
    counterparty_bank_code TEXT CHECK (
        counterparty_bank_code IS NULL OR (
            counterparty_bank_code = btrim(counterparty_bank_code, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(counterparty_bank_code) BETWEEN 1 AND 10
        )
    ),
    -- The bank reference fields a future contract-matching step (PR 3.7)
    -- would key off of — the same free-text shape `payments.reference`
    -- already uses, just split into the three symbols a Czech domestic
    -- transfer actually carries instead of one combined field.
    variable_symbol TEXT CHECK (
        variable_symbol IS NULL OR (
            variable_symbol = btrim(variable_symbol, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(variable_symbol) BETWEEN 1 AND 20
        )
    ),
    constant_symbol TEXT CHECK (
        constant_symbol IS NULL OR (
            constant_symbol = btrim(constant_symbol, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(constant_symbol) BETWEEN 1 AND 10
        )
    ),
    specific_symbol TEXT CHECK (
        specific_symbol IS NULL OR (
            specific_symbol = btrim(specific_symbol, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(specific_symbol) BETWEEN 1 AND 20
        )
    ),
    description TEXT CHECK (
        description IS NULL OR (
            description = btrim(description, ' ' || chr(9) || chr(10) || chr(11) || chr(12) || chr(13))
            AND char_length(description) BETWEEN 1 AND 1000
        )
    ),
    -- Stable per format: Fio's own "ID pohybu" for fio_csv (already
    -- globally unique per Fio's own system); for abo, a composite of
    -- every field (including the record's own item-identification
    -- number) that together identifies a real transaction (see
    -- domain::bank_statement_import's module doc comment) — never
    -- re-derived from mutable state, so re-uploading the same file (or
    -- an overlapping date range) always collides on this column instead
    -- of staging the same real transaction twice.
    source_identifier TEXT NOT NULL CHECK (char_length(source_identifier) BETWEEN 1 AND 200),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT staged_payment_candidates_import_workspace_fkey
        FOREIGN KEY (import_id, workspace_id)
        REFERENCES bank_statement_imports (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT staged_payment_candidates_source_identifier_unique
        UNIQUE (workspace_id, source_identifier)
);

CREATE INDEX staged_payment_candidates_workspace_import_idx
    ON staged_payment_candidates (workspace_id, import_id);
