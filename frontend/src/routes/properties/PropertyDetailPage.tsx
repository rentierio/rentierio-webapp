import { useState } from "react";

import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";

import { useArchiveProperty } from "@/api/useArchiveProperty";
import { useArchiveUnit } from "@/api/useArchiveUnit";
import { usePropertyDetail } from "@/api/usePropertyDetail";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { ArchivePropertyDialog } from "@/components/properties/ArchivePropertyDialog";
import { UnitEditDialog } from "@/components/properties/UnitEditDialog";
import { formatArea, formatFloor, formatUnitType } from "@/components/properties/unitOptions";

function pluralizeUnitsTotal(count: number): string {
  if (count === 1) {
    return "1 jednotka";
  }
  if (count >= 2 && count <= 4) {
    return `${count} jednotky`;
  }
  return `${count} jednotek`;
}

export function PropertyDetailPage() {
  const { propertyId } = useParams({ from: "/app/properties/$propertyId" });
  const { created, editUnit, addUnit } = useSearch({ from: "/app/properties/$propertyId" });
  const navigate = useNavigate({ from: "/app/properties/$propertyId" });
  const propertyQuery = usePropertyDetail(propertyId);
  const archiveProperty = useArchiveProperty(propertyId);
  const archiveUnit = useArchiveUnit();

  function closeUnitDialog() {
    void navigate({ search: (prev) => ({ ...prev, editUnit: undefined, addUnit: undefined }) });
  }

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
  const editingUnit = editUnit ? (property.units.find((unit) => unit.id === editUnit) ?? null) : null;
  const isUnitDialogOpen = editingUnit !== null || addUnit === true;

  return (
    <div className="flex flex-col gap-6">
      {created ? (
        <Alert tone="info">Nemovitost byla úspěšně vytvořena.</Alert>
      ) : null}

      <nav className="text-sm text-slate-500">
        <Link to="/app/properties" className="hover:text-slate-700 hover:underline">
          Nemovitosti
        </Link>
        <span> · {property.name}</span>
      </nav>

      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-3">
            <h1 className="text-2xl font-semibold tracking-tight text-slate-900">{property.name}</h1>
            <StatusBadge tone={isActive ? "positive" : "neutral"}>
              {isActive ? "Aktivní" : "Archivováno"}
            </StatusBadge>
          </div>
          <p className="text-sm text-slate-600">
            {property.formattedAddress} · {pluralizeUnitsTotal(property.units.length)}
          </p>
        </div>
        {isActive ? (
          <div className="flex items-center gap-3">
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
          </div>
        ) : null}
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
            to="/app/properties/$propertyId"
            params={{ propertyId }}
            search={(prev) => ({ ...prev, addUnit: true })}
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
        // See ContractsListPage.tsx for why this is a plain `<div>` grid
        // rather than `<Card className="p-0">` — the `.p-6`/`.p-0`
        // cascade-order footgun.
        <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
          <div className="overflow-x-auto">
            <div className="min-w-[720px]">
              <div className="grid grid-cols-[1.3fr_1fr_1.2fr_140px] gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2.5 text-xs font-medium uppercase tracking-[0.04em] text-slate-500">
                <span>Jednotka</span>
                <span>Parametry</span>
                <span>Nájemník</span>
                <span>Akce</span>
              </div>
              {property.units.map((unit) => {
                const floor = formatFloor(unit.floorNumber, unit.floorLabel);
                const area = formatArea(unit.areaM2);
                const parameters = [unit.disposition, area].filter(Boolean).join(" · ");
                return (
                  <div
                    key={unit.id}
                    className="grid grid-cols-[1.3fr_1fr_1.2fr_140px] gap-4 border-b border-slate-100 px-5 py-3 text-sm"
                  >
                    <span className="self-center">
                      {/* Every unit here is active by construction — this
                          endpoint only ever returns active units (see
                          db::units::list_active_for_property) — so there
                          is no per-unit status to show; the property-level
                          badge above already covers the property's own
                          status. */}
                      <Link
                        to="/app/units/$unitId"
                        params={{ unitId: unit.id }}
                        className="block font-medium text-brand-700 hover:underline"
                      >
                        {unit.name}
                      </Link>
                      <span className="block text-[13px] text-slate-500">
                        {formatUnitType(unit.unitType)}
                        {floor ? ` · ${floor}` : ""}
                      </span>
                    </span>
                    <span className="self-center text-slate-700">{parameters || "—"}</span>
                    <span className="self-center text-slate-700">
                      {unit.currentTenant ? (
                        <Link
                          to="/app/contracts/$contractId"
                          params={{ contractId: unit.currentTenant.contractId }}
                          className="text-brand-700 hover:underline"
                        >
                          {unit.currentTenant.firstName} {unit.currentTenant.lastName}
                        </Link>
                      ) : (
                        <span className="text-slate-500">Volné</span>
                      )}
                    </span>
                    <span className="flex items-center gap-3 self-center">
                      <Link
                        to="/app/properties/$propertyId"
                        params={{ propertyId }}
                        search={(prev) => ({ ...prev, editUnit: unit.id })}
                        className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
                        aria-label={`Upravit jednotku ${unit.name}`}
                      >
                        Upravit
                      </Link>
                      <button
                        type="button"
                        className="text-[13px] font-medium text-slate-600 hover:text-slate-800"
                        aria-label={`Archivovat jednotku ${unit.name}`}
                        onClick={() => setUnitPendingArchive(unit.id)}
                      >
                        Archivovat
                      </button>
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {isUnitDialogOpen ? (
        <UnitEditDialog
          key={editingUnit?.id ?? "add"}
          propertyId={propertyId}
          propertyName={property.name}
          unit={editingUnit}
          onClose={closeUnitDialog}
          onSaved={closeUnitDialog}
        />
      ) : null}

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
