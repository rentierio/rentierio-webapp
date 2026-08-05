-- People and rental contracts: Phase 1b. Every row carries workspace_id and
-- every query against these tables must constrain the active workspace
-- (see .agents/architecture.md and CLAUDE.md).
--
-- Core domain principle: a rentable unit must never directly reference a
-- tenant. A person becomes a tenant only by appearing as a party on a
-- rental contract (persons -> rental_contract_parties -> rental_contracts
-- -> units). There is no "current tenant" column anywhere on units, and no
-- persistent entity named "Tenant" — only Person.

-- btree_gist lets a GiST exclusion constraint compare plain equality
-- (unit_id) alongside a range overlap (the occupancy period) in the same
-- index, which is what the overlap-prevention constraint below needs.
CREATE EXTENSION IF NOT EXISTS btree_gist;

-- units did not previously need a (id, workspace_id) uniqueness guarantee
-- of its own (only properties did, for units' own composite FK). A
-- rental_contracts(unit_id, workspace_id) composite FK against units needs
-- one now, for the same cross-workspace-attachment protection. Added here
-- rather than editing the already-committed properties/units migration.
ALTER TABLE units ADD CONSTRAINT units_id_workspace_id_unique UNIQUE (id, workspace_id);

CREATE TABLE persons (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    first_name TEXT NOT NULL CHECK (char_length(first_name) BETWEEN 1 AND 100),
    last_name TEXT NOT NULL CHECK (char_length(last_name) BETWEEN 1 AND 100),
    email TEXT CHECK (email IS NULL OR char_length(email) BETWEEN 1 AND 254),
    phone TEXT CHECK (phone IS NULL OR char_length(phone) BETWEEN 1 AND 30),
    date_of_birth DATE,
    street TEXT CHECK (street IS NULL OR char_length(street) BETWEEN 1 AND 200),
    house_number TEXT CHECK (house_number IS NULL OR char_length(house_number) BETWEEN 1 AND 20),
    address_line_2 TEXT CHECK (address_line_2 IS NULL OR char_length(address_line_2) BETWEEN 1 AND 200),
    city TEXT CHECK (city IS NULL OR char_length(city) BETWEEN 1 AND 100),
    postal_code TEXT CHECK (postal_code IS NULL OR char_length(postal_code) BETWEEN 1 AND 20),
    country_code TEXT CHECK (country_code IS NULL OR country_code ~ '^[A-Z]{2}$'),
    note TEXT CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 2000),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Referenced by rental_contract_parties(person_id, workspace_id) below,
    -- so the database itself rejects attaching a person from another
    -- workspace to a contract.
    CONSTRAINT persons_id_workspace_id_unique UNIQUE (id, workspace_id),
    -- The permanent address is either fully absent or fully present
    -- (address_line_2 excepted) — mirrors domain::person's "complete
    -- minimum address" validation rule as a database-level backstop.
    CONSTRAINT persons_address_all_or_nothing CHECK (
        (street IS NULL AND house_number IS NULL AND city IS NULL AND postal_code IS NULL AND country_code IS NULL)
        OR
        (street IS NOT NULL AND house_number IS NOT NULL AND city IS NOT NULL AND postal_code IS NOT NULL AND country_code IS NOT NULL)
    )
);

CREATE INDEX persons_workspace_id_idx ON persons (workspace_id);
CREATE INDEX persons_workspace_id_status_idx ON persons (workspace_id, status);
-- Supports the default person list ordering (by name) scoped to a workspace.
CREATE INDEX persons_workspace_id_last_name_first_name_idx
    ON persons (workspace_id, last_name, first_name);

CREATE TABLE rental_contracts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    unit_id UUID NOT NULL,
    contract_number TEXT CHECK (contract_number IS NULL OR char_length(contract_number) BETWEEN 1 AND 50),
    status TEXT NOT NULL DEFAULT 'confirmed' CHECK (status IN ('confirmed', 'cancelled', 'terminated')),
    starts_on DATE NOT NULL,
    -- Inclusive: the last day the rental period covers. NULL means an
    -- indefinite contract with no planned end date.
    ends_on DATE,
    -- Only set once status = 'terminated'; the effective, possibly-shorter
    -- occupied interval then runs starts_on..=terminated_on, while ends_on
    -- keeps recording the originally planned end date for history.
    terminated_on DATE,
    monthly_rent_amount_minor BIGINT NOT NULL
        CHECK (monthly_rent_amount_minor > 0 AND monthly_rent_amount_minor <= 10000000000),
    currency_code TEXT NOT NULL CHECK (currency_code ~ '^[A-Z]{3}$'),
    payment_due_day INTEGER NOT NULL CHECK (payment_due_day BETWEEN 1 AND 31),
    -- A contractual term only — not evidence an actual deposit was
    -- collected (see CLAUDE.md's "Required deposit as contractual terms
    -- only"). May be zero.
    required_deposit_amount_minor BIGINT NOT NULL
        CHECK (required_deposit_amount_minor >= 0 AND required_deposit_amount_minor <= 10000000000),
    note TEXT CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 2000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Referenced by rental_contract_parties(contract_id, workspace_id)
    -- below.
    CONSTRAINT rental_contracts_id_workspace_id_unique UNIQUE (id, workspace_id),
    -- Composite FK: a contract's workspace must match its unit's
    -- workspace — the database-level backstop against attaching a
    -- contract to a unit from another workspace, in addition to the
    -- application always resolving unit_id through a workspace-scoped
    -- lookup first.
    CONSTRAINT rental_contracts_unit_id_workspace_id_fkey
        FOREIGN KEY (unit_id, workspace_id)
        REFERENCES units (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT rental_contracts_ends_on_not_before_starts_on
        CHECK (ends_on IS NULL OR ends_on >= starts_on),
    CONSTRAINT rental_contracts_terminated_on_matches_status CHECK (
        (status = 'terminated' AND terminated_on IS NOT NULL)
        OR (status != 'terminated' AND terminated_on IS NULL)
    ),
    CONSTRAINT rental_contracts_terminated_on_not_before_starts_on
        CHECK (terminated_on IS NULL OR terminated_on >= starts_on),
    CONSTRAINT rental_contracts_terminated_on_not_after_ends_on
        CHECK (terminated_on IS NULL OR ends_on IS NULL OR terminated_on <= ends_on)
);

CREATE INDEX rental_contracts_workspace_id_idx ON rental_contracts (workspace_id);
CREATE INDEX rental_contracts_unit_id_idx ON rental_contracts (unit_id);
CREATE INDEX rental_contracts_workspace_id_status_idx ON rental_contracts (workspace_id, status);
CREATE INDEX rental_contracts_starts_on_idx ON rental_contracts (starts_on);
CREATE INDEX rental_contracts_ends_on_idx ON rental_contracts (ends_on);

-- Prevents two occupancy-producing contracts (confirmed or terminated —
-- cancelled contracts never occupy the unit and are excluded via the WHERE
-- clause) from overlapping on the same unit. The effective occupied range
-- is starts_on..=terminated_on for a terminated contract (preserving its
-- historical interval, not excluding it entirely) or starts_on..=ends_on
-- for a confirmed one (unbounded above when ends_on is NULL, i.e. an
-- indefinite contract). daterange(..., '[]') is inclusive of both bounds
-- as given, but Postgres canonicalizes a discrete range's upper bound to
-- exclusive internally (so an inclusive ends_on of 2027-12-31 becomes
-- "< 2028-01-01"), which is exactly what makes a following contract
-- starting 2028-01-01 adjacent, not overlapping.
ALTER TABLE rental_contracts
    ADD CONSTRAINT rental_contracts_no_overlapping_occupancy
    EXCLUDE USING gist (
        unit_id WITH =,
        daterange(
            starts_on,
            CASE WHEN status = 'terminated' THEN terminated_on ELSE ends_on END,
            '[]'
        ) WITH &&
    )
    WHERE (status IN ('confirmed', 'terminated'));

CREATE TABLE rental_contract_parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    contract_id UUID NOT NULL,
    person_id UUID NOT NULL,
    -- Only "tenant" exists in this phase — every party a contract has right
    -- now is a tenant, distinguished from one another only by
    -- is_primary_contact, not by a separate "co_tenant" role.
    role TEXT NOT NULL DEFAULT 'tenant' CHECK (role IN ('tenant')),
    is_primary_contact BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT rental_contract_parties_contract_id_workspace_id_fkey
        FOREIGN KEY (contract_id, workspace_id)
        REFERENCES rental_contracts (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT rental_contract_parties_person_id_workspace_id_fkey
        FOREIGN KEY (person_id, workspace_id)
        REFERENCES persons (id, workspace_id)
        ON DELETE CASCADE,
    -- The same person cannot appear twice on the same contract.
    CONSTRAINT rental_contract_parties_contract_person_unique UNIQUE (contract_id, person_id)
);

CREATE INDEX rental_contract_parties_workspace_id_idx ON rental_contract_parties (workspace_id);
CREATE INDEX rental_contract_parties_contract_id_idx ON rental_contract_parties (contract_id);
CREATE INDEX rental_contract_parties_person_id_idx ON rental_contract_parties (person_id);

-- At most one primary contact per contract. The application/transactional
-- layer enforces "at least one" (a unique index alone can only prevent
-- duplicates, not require presence).
CREATE UNIQUE INDEX rental_contract_parties_one_primary_contact_per_contract
    ON rental_contract_parties (contract_id)
    WHERE is_primary_contact;
