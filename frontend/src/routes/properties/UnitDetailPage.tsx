import { useState } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/http";
import type { ContractSummary } from "@/api/rentalContracts";
import { useArchiveUnit } from "@/api/useArchiveUnit";
import { useUnit } from "@/api/useUnit";
import { useUnitContracts } from "@/api/useUnitContracts";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  formatContractPeriod,
  isCurrentlyOccupying,
  TEMPORAL_STATE_LABELS,
  TEMPORAL_STATE_TONES,
} from "@/components/contracts/contractOptions";
import { formatArea, formatFloor, formatUnitType } from "@/components/properties/unitOptions";
import { todayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

function ContractRow({ contract }: { contract: ContractSummary }) {
  const tenantNames = contract.parties.map((party) => `${party.firstName} ${party.lastName}`).join(", ");
  return (
    <li>
      <Link
        to="/app/contracts/$contractId"
        params={{ contractId: contract.id }}
        className="block focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
      >
        <Card className="flex flex-wrap items-center justify-between gap-3 transition-shadow hover:shadow-md">
          <div>
            <p className="font-medium text-slate-900">{tenantNames || "Bez nájemníka"}</p>
            <p className="text-sm text-slate-500">
              {formatContractPeriod(contract.startsOn, contract.endsOn)} ·{" "}
              {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}/měsíc
            </p>
          </div>
          <StatusBadge tone={TEMPORAL_STATE_TONES[contract.temporalState]}>
            {TEMPORAL_STATE_LABELS[contract.temporalState]}
          </StatusBadge>
        </Card>
      </Link>
    </li>
  );
}

export function UnitDetailPage() {
  const { unitId } = useParams({ from: "/app/units/$unitId" });
  const unitQuery = useUnit(unitId);
  const contractsQuery = useUnitContracts(unitId);
  const archiveUnit = useArchiveUnit();
  const navigate = useNavigate();

  const [showArchiveConfirm, setShowArchiveConfirm] = useState(false);
  const [archiveError, setArchiveError] = useState<string | null>(null);

  if (unitQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme jednotku…</p>;
  }

  if (unitQuery.isError) {
    return (
      <Alert tone="warning" title="Tato jednotka nebyla nalezena.">
        <Link to="/app/properties" className="font-medium underline">
          Zpět na seznam nemovitostí
        </Link>
      </Alert>
    );
  }

  const unit = unitQuery.data;
  const isActive = unit.status === "active";
  const contracts = contractsQuery.data?.contracts ?? [];
  // Occupancy is never stored on the unit — it is always derived here from
  // the unit's contracts, per CLAUDE.md's "Properties and units" rule.
  // `isCurrentlyOccupying` (not just `temporalState === "active"`) so a
  // contract terminated ahead of its planned end but not yet in effect
  // still shows as current occupancy here, matching the people list, the
  // archive block, and a new contract's overlap check.
  const today = todayIsoDate();
  const currentContractIds = new Set(
    contracts.filter((c) => isCurrentlyOccupying(c, today)).map((c) => c.id),
  );
  const currentContracts = contracts.filter((c) => currentContractIds.has(c.id));
  const upcomingContracts = contracts.filter((c) => c.temporalState === "upcoming");
  const historicalContracts = contracts.filter(
    (c) => ["ended", "terminated", "cancelled"].includes(c.temporalState) && !currentContractIds.has(c.id),
  );

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title={unit.name}
          description={`${formatUnitType(unit.unitType)}${
            formatFloor(unit.floorNumber, unit.floorLabel) ? ` · ${formatFloor(unit.floorNumber, unit.floorLabel)}` : ""
          }`}
        />
        <div className="flex items-center gap-3">
          <StatusBadge tone={isActive ? "positive" : "neutral"}>
            {isActive ? "Aktivní" : "Archivováno"}
          </StatusBadge>
          {isActive ? (
            <>
              <Link
                to="/app/units/$unitId/contracts/new"
                params={{ unitId }}
                className={buttonClasses("primary")}
              >
                Sjednat smlouvu
              </Link>
              <Link
                to="/app/units/$unitId/edit"
                params={{ unitId }}
                className={buttonClasses("secondary")}
                aria-label={`Upravit jednotku ${unit.name}`}
              >
                Upravit
              </Link>
              <button
                type="button"
                className={buttonClasses("secondary")}
                aria-label={`Archivovat jednotku ${unit.name}`}
                onClick={() => setShowArchiveConfirm(true)}
              >
                Archivovat
              </button>
            </>
          ) : null}
        </div>
      </div>

      <Card className="grid gap-4 sm:grid-cols-2">
        <div>
          <p className="text-sm text-slate-500">Označení jednotky</p>
          <p className="text-sm text-slate-900">{unit.unitNumber ?? "—"}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Dispozice</p>
          <p className="text-sm text-slate-900">{unit.disposition ?? "—"}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Plocha</p>
          <p className="text-sm text-slate-900">{formatArea(unit.areaM2) ?? "—"}</p>
        </div>
        {unit.note ? (
          <div className="sm:col-span-2">
            <p className="text-sm text-slate-500">Poznámka</p>
            <p className="text-sm text-slate-900">{unit.note}</p>
          </div>
        ) : null}
      </Card>

      <div>
        <h2 className="text-lg font-semibold text-slate-900">Aktuální nájemníci</h2>
      </div>
      {contractsQuery.isPending ? (
        <p className="text-sm text-slate-500">Načítáme smlouvy…</p>
      ) : contractsQuery.isError ? (
        <Alert tone="warning" title="Smlouvy se nepodařilo načíst.">
          <div className="flex items-center justify-between gap-4">
            <span>Zkuste to prosím znovu.</span>
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void contractsQuery.refetch()}
            >
              Zkusit znovu
            </button>
          </div>
        </Alert>
      ) : currentContracts.length === 0 ? (
        <EmptyState
          title="Jednotka je volná"
          description="Tato jednotka nemá žádnou aktuálně platnou nájemní smlouvu."
        />
      ) : (
        <ul className="flex flex-col gap-3">
          {currentContracts.map((contract) => (
            <ContractRow key={contract.id} contract={contract} />
          ))}
        </ul>
      )}

      {upcomingContracts.length > 0 ? (
        <>
          <div>
            <h2 className="text-lg font-semibold text-slate-900">Nadcházející smlouvy</h2>
          </div>
          <ul className="flex flex-col gap-3">
            {upcomingContracts.map((contract) => (
              <ContractRow key={contract.id} contract={contract} />
            ))}
          </ul>
        </>
      ) : null}

      {historicalContracts.length > 0 ? (
        <>
          <div>
            <h2 className="text-lg font-semibold text-slate-900">Historie smluv</h2>
          </div>
          <ul className="flex flex-col gap-3">
            {historicalContracts.map((contract) => (
              <ContractRow key={contract.id} contract={contract} />
            ))}
          </ul>
        </>
      ) : null}

      <ConfirmDialog
        open={showArchiveConfirm}
        title="Archivovat jednotku?"
        confirmLabel="Archivovat"
        confirmingLabel="Archivujeme…"
        isConfirming={archiveUnit.isPending}
        errorMessage={archiveError}
        onCancel={() => {
          setShowArchiveConfirm(false);
          setArchiveError(null);
        }}
        onConfirm={() => {
          setArchiveError(null);
          archiveUnit.mutate(unitId, {
            onSuccess: () => {
              setShowArchiveConfirm(false);
              void navigate({
                to: "/app/properties/$propertyId",
                params: { propertyId: unit.propertyId },
              });
            },
            onError: (error) => {
              setArchiveError(
                error instanceof ApiRequestError && error.code === "unit_has_current_or_future_contract"
                  ? "Jednotku nelze archivovat, dokud má aktuální nebo budoucí nájemní smlouvu."
                  : "Jednotku se nepodařilo archivovat.",
              );
            },
          });
        }}
      >
        Jednotka zmizí z aktivního seznamu. Historická data zůstanou zachována — nic se fyzicky
        nemaže.
      </ConfirmDialog>
    </div>
  );
}
