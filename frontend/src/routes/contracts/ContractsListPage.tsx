import { useState } from "react";

import { Link } from "@tanstack/react-router";

import type { ContractListFilter } from "@/api/rentalContracts";
import { useContracts } from "@/api/useContracts";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { SelectInput } from "@/components/ui/SelectInput";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  formatContractPeriod,
  TEMPORAL_STATE_LABELS,
  TEMPORAL_STATE_TONES,
} from "@/components/contracts/contractOptions";
import { formatMoney } from "@/lib/money";

const FILTER_OPTIONS: { value: ContractListFilter; label: string }[] = [
  { value: "all", label: "Všechny" },
  { value: "current", label: "Aktuální" },
  { value: "upcoming", label: "Nadcházející" },
  { value: "historical", label: "Historické" },
  { value: "cancelled", label: "Zrušené" },
];

export function ContractsListPage() {
  const [filter, setFilter] = useState<ContractListFilter>("all");
  const contractsQuery = useContracts(filter);

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title="Nájemní smlouvy"
          description="Přehled nájemních smluv ve vašem workspace."
        />
        <Link to="/app/contracts/new" className={buttonClasses("primary")}>
          Sjednat smlouvu
        </Link>
      </div>

      <SelectInput
        label="Zobrazit"
        className="max-w-xs"
        value={filter}
        onChange={(event) => setFilter(event.target.value as ContractListFilter)}
      >
        {FILTER_OPTIONS.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </SelectInput>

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
      ) : contractsQuery.data.contracts.length === 0 ? (
        <EmptyState
          title="Zatím žádné smlouvy"
          description="Sjednejte první nájemní smlouvu k některé z vašich jednotek."
          action={
            <Link to="/app/contracts/new" className={buttonClasses("primary")}>
              Sjednat první smlouvu
            </Link>
          }
        />
      ) : (
        <ul className="flex flex-col gap-3">
          {contractsQuery.data.contracts.map((contract) => {
            const tenantNames = contract.parties
              .map((party) => `${party.firstName} ${party.lastName}`)
              .join(", ");
            return (
              <li key={contract.id}>
                <Link
                  to="/app/contracts/$contractId"
                  params={{ contractId: contract.id }}
                  className="block focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                  <Card className="flex flex-wrap items-center justify-between gap-3 transition-shadow hover:shadow-md">
                    <div>
                      <p className="font-medium text-slate-900">
                        {contract.propertyName} · {contract.unitName}
                      </p>
                      <p className="text-sm text-slate-500">{tenantNames || "Bez nájemníka"}</p>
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
          })}
        </ul>
      )}
    </div>
  );
}
