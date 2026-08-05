import { useState } from "react";

import { Link, useParams, useSearch } from "@tanstack/react-router";

import { useArchiveProperty } from "@/api/useArchiveProperty";
import { useArchiveUnit } from "@/api/useArchiveUnit";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { ArchivePropertyDialog } from "@/components/properties/ArchivePropertyDialog";
import { formatArea, formatFloor, formatUnitType } from "@/components/properties/unitOptions";

export function PropertyDetailPage() {
  const { propertyId } = useParams({ from: "/app/properties/$propertyId" });
  const { created } = useSearch({ from: "/app/properties/$propertyId" });
  const propertyQuery = usePropertyDetail(propertyId);
  const archiveProperty = useArchiveProperty(propertyId);
  const archiveUnit = useArchiveUnit();

  const [showArchiveProperty, setShowArchiveProperty] = useState(false);
  const [unitPendingArchive, setUnitPendingArchive] = useState<string | null>(null);
  const [archivePropertyError, setArchivePropertyError] = useState<string | null>(null);
  const [archiveUnitError, setArchiveUnitError] = useState<string | null>(null);

  if (propertyQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme nemovitost…</p>;
  }

  if (propertyQuery.isError) {
    const notFound = propertyQuery.error.code === "property_not_found";
    return (
      <Alert tone="warning" title={notFound ? "Tato nemovitost nebyla nalezena." : "Nemovitost se nepodařilo načíst."}>
        <div className="flex items-center justify-between gap-4">
          <Link to="/app/properties" className="font-medium underline">
            Zpět na seznam nemovitostí
          </Link>
          {notFound ? null : (
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void propertyQuery.refetch()}
            >
              Zkusit znovu
            </button>
          )}
        </div>
      </Alert>
    );
  }

  const property = propertyQuery.data;
  const isActive = property.status === "active";

  return (
    <div className="flex flex-col gap-6">
      {created ? (
        <Alert tone="info">Nemovitost byla úspěšně vytvořena.</Alert>
      ) : null}

      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading title={property.name} description={property.formattedAddress} />
        <div className="flex items-center gap-3">
          <StatusBadge tone={isActive ? "positive" : "neutral"}>
            {isActive ? "Aktivní" : "Archivováno"}
          </StatusBadge>
          {isActive ? (
            <>
              <Link
                to="/app/properties/$propertyId/edit"
                params={{ propertyId }}
                className={buttonClasses("secondary")}
                aria-label={`Upravit nemovitost ${property.name}`}
              >
                Upravit
              </Link>
              <button
                type="button"
                className={buttonClasses("secondary")}
                aria-label={`Archivovat nemovitost ${property.name}`}
                onClick={() => setShowArchiveProperty(true)}
              >
                Archivovat
              </button>
            </>
          ) : null}
        </div>
      </div>

      {property.note ? (
        <Card>
          <p className="text-sm text-slate-500">Poznámka</p>
          <p className="mt-1 text-sm text-slate-800">{property.note}</p>
        </Card>
      ) : null}

      <div className="flex items-center justify-between gap-4">
        <h2 className="text-lg font-semibold text-slate-900">Jednotky</h2>
        {isActive ? (
          <Link
            to="/app/properties/$propertyId/units/new"
            params={{ propertyId }}
            className={buttonClasses("primary")}
          >
            Přidat jednotku
          </Link>
        ) : null}
      </div>

      {property.units.length === 0 ? (
        <EmptyState
          title="Zatím žádné jednotky"
          description="Přidejte první jednotku k této nemovitosti."
        />
      ) : (
        <ul className="grid gap-4 sm:grid-cols-2">
          {property.units.map((unit) => {
            const floor = formatFloor(unit.floorNumber, unit.floorLabel);
            const area = formatArea(unit.areaM2);
            return (
              <li key={unit.id}>
                <Card className="flex h-full flex-col gap-2">
                  {/* Every unit here is active by construction — this
                      endpoint only ever returns active units (see
                      db::units::list_active_for_property) — so there is
                      no per-unit status to show; the property-level badge
                      above already covers the property's own status. */}
                  <Link
                    to="/app/units/$unitId"
                    params={{ unitId: unit.id }}
                    className="font-semibold text-slate-900 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                  >
                    {unit.name}
                  </Link>
                  <p className="text-sm text-slate-600">
                    {formatUnitType(unit.unitType)}
                    {floor ? ` · ${floor}` : ""}
                    {unit.unitNumber ? ` · č. ${unit.unitNumber}` : ""}
                  </p>
                  {unit.disposition || area ? (
                    <p className="text-sm text-slate-500">
                      {[unit.disposition, area].filter(Boolean).join(" · ")}
                    </p>
                  ) : null}
                  <div className="mt-auto flex gap-3 pt-2">
                    <Link
                      to="/app/units/$unitId/edit"
                      params={{ unitId: unit.id }}
                      className="text-sm font-medium text-brand-700 hover:underline"
                      aria-label={`Upravit jednotku ${unit.name}`}
                    >
                      Upravit
                    </Link>
                    <button
                      type="button"
                      className="text-sm font-medium text-slate-600 hover:underline"
                      aria-label={`Archivovat jednotku ${unit.name}`}
                      onClick={() => setUnitPendingArchive(unit.id)}
                    >
                      Archivovat
                    </button>
                  </div>
                </Card>
              </li>
            );
          })}
        </ul>
      )}

      <ArchivePropertyDialog
        open={showArchiveProperty}
        activeUnitCount={property.units.length}
        isArchiving={archiveProperty.isPending}
        errorMessage={archivePropertyError}
        onCancel={() => {
          setShowArchiveProperty(false);
          setArchivePropertyError(null);
        }}
        onConfirm={(cascadeArchiveUnits) => {
          setArchivePropertyError(null);
          archiveProperty.mutate(cascadeArchiveUnits, {
            onSuccess: () => setShowArchiveProperty(false),
            onError: () => setArchivePropertyError("Nemovitost se nepodařilo archivovat."),
          });
        }}
      />

      <ConfirmDialog
        open={unitPendingArchive !== null}
        title="Archivovat jednotku?"
        confirmLabel="Archivovat"
        confirmingLabel="Archivujeme…"
        isConfirming={archiveUnit.isPending}
        errorMessage={archiveUnitError}
        onCancel={() => {
          setUnitPendingArchive(null);
          setArchiveUnitError(null);
        }}
        onConfirm={() => {
          if (unitPendingArchive) {
            setArchiveUnitError(null);
            archiveUnit.mutate(unitPendingArchive, {
              onSuccess: () => setUnitPendingArchive(null),
              onError: () => setArchiveUnitError("Jednotku se nepodařilo archivovat."),
            });
          }
        }}
      >
        Jednotka zmizí z aktivního seznamu. Historická data zůstanou zachována — nic se fyzicky
        nemaže.
      </ConfirmDialog>
    </div>
  );
}
