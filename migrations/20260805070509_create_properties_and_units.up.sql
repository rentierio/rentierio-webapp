-- Properties and rentable units: the first tenant-management business
-- entities. Every row carries workspace_id and every query against these
-- tables must constrain the active workspace (see .agents/architecture.md
-- and CLAUDE.md).
--
-- A property represents a physical address or building. A unit represents
-- an individually managed rentable space located at a property (apartment,
-- house, room, garage, commercial space, ...). Units intentionally do not
-- reference a tenant: a person is connected to a unit through a rental
-- contract in a later phase, never directly.

CREATE TABLE properties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    street TEXT NOT NULL CHECK (char_length(street) BETWEEN 1 AND 200),
    house_number TEXT NOT NULL CHECK (char_length(house_number) BETWEEN 1 AND 20),
    address_line_2 TEXT CHECK (address_line_2 IS NULL OR char_length(address_line_2) BETWEEN 1 AND 200),
    city TEXT NOT NULL CHECK (char_length(city) BETWEEN 1 AND 100),
    postal_code TEXT NOT NULL CHECK (char_length(postal_code) BETWEEN 1 AND 20),
    country_code TEXT NOT NULL CHECK (country_code ~ '^[A-Z]{2}$'),
    note TEXT CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 2000),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Referenced by units(property_id, workspace_id) below so the database
    -- itself rejects attaching a unit to a property in another workspace.
    CONSTRAINT properties_id_workspace_id_unique UNIQUE (id, workspace_id)
);

CREATE INDEX properties_workspace_id_idx ON properties (workspace_id);
CREATE INDEX properties_workspace_id_status_idx ON properties (workspace_id, status);

CREATE TABLE units (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    property_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 150),
    unit_number TEXT CHECK (unit_number IS NULL OR char_length(unit_number) BETWEEN 1 AND 20),
    unit_type TEXT NOT NULL CHECK (
        unit_type IN ('apartment', 'house', 'room', 'garage', 'commercial', 'other')
    ),
    floor_number INTEGER CHECK (floor_number IS NULL OR floor_number BETWEEN -20 AND 300),
    floor_label TEXT CHECK (floor_label IS NULL OR char_length(floor_label) BETWEEN 1 AND 100),
    disposition TEXT CHECK (disposition IS NULL OR char_length(disposition) BETWEEN 1 AND 50),
    area_m2 DOUBLE PRECISION CHECK (area_m2 IS NULL OR (area_m2 > 0 AND area_m2 <= 100000)),
    note TEXT CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 2000),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Composite FK: a unit's workspace must match its property's workspace.
    -- This is the database-level backstop against cross-workspace
    -- attachment, in addition to the application always resolving
    -- property_id through a workspace-scoped lookup first.
    CONSTRAINT units_property_id_workspace_id_fkey
        FOREIGN KEY (property_id, workspace_id)
        REFERENCES properties (id, workspace_id)
        ON DELETE CASCADE
);

CREATE INDEX units_property_id_idx ON units (property_id);
CREATE INDEX units_workspace_id_idx ON units (workspace_id);
CREATE INDEX units_property_id_status_idx ON units (property_id, status);
CREATE INDEX units_property_id_floor_number_idx ON units (property_id, floor_number);

-- Active unit names must be unique within a property using a normalized
-- (trimmed, case-insensitive) comparison. The same name may repeat across
-- different properties, and an archived unit's name is no longer reserved.
CREATE UNIQUE INDEX units_property_id_active_name_normalized_unique
    ON units (property_id, lower(btrim(name)))
    WHERE status = 'active';
