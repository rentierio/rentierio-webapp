-- Utility meter registry (Phase 5, PR 5.1). A meter is a physical device
-- attached to a property (a "main meter") or, optionally, to one of that
-- property's units (a "sub-meter") — never directly to a tenant, the same
-- rule properties/units already establish for occupancy.
--
-- Added here rather than in the original properties/units migration: a new
-- composite unique constraint on units so a sub-meter's unit_id can be
-- verified (by a composite foreign key below) to actually belong to the
-- exact property_id/workspace_id stored on the meter row.
ALTER TABLE units
    ADD CONSTRAINT units_id_property_id_workspace_id_unique
    UNIQUE (id, property_id, workspace_id);

CREATE TABLE utility_meters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    property_id UUID NOT NULL,
    unit_id UUID,
    meter_type TEXT NOT NULL CHECK (
        meter_type IN ('electricity', 'cold_water', 'hot_water', 'gas', 'heat', 'custom')
    ),
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 150),
    serial_number TEXT CHECK (serial_number IS NULL OR char_length(serial_number) BETWEEN 1 AND 100),
    measurement_unit TEXT NOT NULL CHECK (char_length(measurement_unit) BETWEEN 1 AND 20),
    decimal_places SMALLINT NOT NULL CHECK (decimal_places BETWEEN 0 AND 6),
    installed_on DATE NOT NULL,
    removed_on DATE CHECK (removed_on IS NULL OR removed_on >= installed_on),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- A meter's workspace must match its property's workspace — the same
    -- database-level backstop units(property_id, workspace_id) already has
    -- against properties(id, workspace_id).
    CONSTRAINT utility_meters_property_id_workspace_id_fkey
        FOREIGN KEY (property_id, workspace_id)
        REFERENCES properties (id, workspace_id)
        ON DELETE CASCADE,
    -- Only checked when unit_id is set (standard MATCH SIMPLE foreign-key
    -- behavior skips the check when any referencing column is NULL): a
    -- sub-meter's unit must belong to the exact property_id/workspace_id
    -- already stored on this same row, so the two can never disagree.
    CONSTRAINT utility_meters_unit_id_property_id_workspace_id_fkey
        FOREIGN KEY (unit_id, property_id, workspace_id)
        REFERENCES units (id, property_id, workspace_id)
        ON DELETE CASCADE
);

CREATE INDEX utility_meters_workspace_id_idx ON utility_meters (workspace_id);
CREATE INDEX utility_meters_property_id_status_idx ON utility_meters (property_id, status);
CREATE INDEX utility_meters_unit_id_status_idx
    ON utility_meters (unit_id, status)
    WHERE unit_id IS NOT NULL;

-- Active serial numbers must be unique within a workspace using a
-- normalized (trimmed, case-insensitive) comparison, so the same physical
-- meter can't be registered twice while both records are active. An
-- archived meter's serial number is no longer reserved, and a meter with no
-- known serial number is never compared at all.
CREATE UNIQUE INDEX utility_meters_active_serial_number_unique
    ON utility_meters (workspace_id, lower(btrim(serial_number)))
    WHERE status = 'active' AND serial_number IS NOT NULL;
