import { useEffect, useRef } from "react";

import { usePeople } from "@/api/usePeople";
import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { personDisplayName } from "@/components/people/personOptions";
import type {
  FinancialStepValues,
  PeriodStepValues,
  TenantFormRow,
  UnitStepValues,
} from "@/components/contracts/wizard/contractWizardModel";
import { CONTRACT_CURRENCY_CODE } from "@/components/contracts/wizard/contractWizardModel";
import { formatContractPeriod } from "@/components/contracts/contractOptions";
import { formatMoney, parseMoneyToMinor } from "@/lib/money";

export function StepContractReview({
  unit,
  tenants,
  period,
  financial,
  isSubmitting,
  submitErrorMessage,
  onEditStep,
  onBack,
  onSubmit,
}: {
  unit: UnitStepValues;
  tenants: TenantFormRow[];
  period: PeriodStepValues;
  financial: FinancialStepValues;
  isSubmitting: boolean;
  submitErrorMessage: string | null;
  onEditStep: (step: 0 | 1 | 2 | 3) => void;
  onBack: () => void;
  onSubmit: () => void;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const peopleQuery = usePeople("active");

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  function tenantLabel(tenant: TenantFormRow): string {
    if (tenant.type === "new") {
      return personDisplayName(tenant.person) || "Nová osoba";
    }
    const found = peopleQuery.data?.people.find((person) => person.id === tenant.personId);
    return found ? personDisplayName(found) : "Vybraná osoba";
  }

  const monthlyRentMinor = parseMoneyToMinor(financial.monthlyRentAmount) ?? 0;
  const depositMinor = parseMoneyToMinor(financial.requiredDepositAmount) ?? 0;

  return (
    <div className="flex flex-col gap-6">
      <div>
        <h2 ref={headingRef} tabIndex={-1} className="text-lg font-semibold text-slate-900 outline-none">
          Kontrola a uložení
        </h2>
        <p className="mt-1 text-sm text-slate-600">
          Zkontrolujte údaje. Uložením se smlouva, případné nové osoby a jejich role vytvoří
          najednou.
        </p>
      </div>

      {submitErrorMessage ? (
        <Alert tone="warning" title="Uložení se nezdařilo">
          {submitErrorMessage}
        </Alert>
      ) : null}

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">Jednotka</p>
            <p className="text-base font-semibold text-slate-900">
              {unit.propertyName} · {unit.unitName}
            </p>
          </div>
          <Button type="button" variant="ghost" aria-label="Upravit jednotku" onClick={() => onEditStep(0)}>
            Upravit
          </Button>
        </div>
      </Card>

      <Card>
        <div className="flex items-start justify-between gap-4">
          <p className="text-sm text-slate-500">Nájemníci ({tenants.length})</p>
          <Button type="button" variant="ghost" aria-label="Upravit nájemníky" onClick={() => onEditStep(1)}>
            Upravit
          </Button>
        </div>
        <ul className="mt-3 flex flex-col gap-2">
          {tenants.map((tenant, index) => (
            <li key={index} className="rounded-md border border-slate-200 px-3 py-2 text-sm">
              <span className="font-medium text-slate-900">{tenantLabel(tenant)}</span>{" "}
              <span className="text-slate-500">
                {tenant.isPrimaryContact ? "· hlavní kontakt" : ""}
              </span>
            </li>
          ))}
        </ul>
      </Card>

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">Doba nájmu</p>
            <p className="text-base text-slate-900">
              {formatContractPeriod(period.startsOn, period.isIndefinite ? null : period.endsOn)}
            </p>
            {period.contractNumber ? (
              <p className="text-sm text-slate-500">Číslo smlouvy: {period.contractNumber}</p>
            ) : null}
          </div>
          <Button type="button" variant="ghost" aria-label="Upravit dobu nájmu" onClick={() => onEditStep(2)}>
            Upravit
          </Button>
        </div>
      </Card>

      <Card>
        <div className="flex items-start justify-between gap-4">
          <div>
            <p className="text-sm text-slate-500">Finanční podmínky</p>
            <p className="text-base text-slate-900">
              {formatMoney(monthlyRentMinor, CONTRACT_CURRENCY_CODE)}/měsíc
            </p>
            <p className="text-sm text-slate-500">
              Kauce: {formatMoney(depositMinor, CONTRACT_CURRENCY_CODE)} · Splatnost: {financial.paymentDueDay}. den v měsíci
            </p>
            {financial.note ? <p className="mt-2 text-sm text-slate-600">{financial.note}</p> : null}
          </div>
          <Button
            type="button"
            variant="ghost"
            aria-label="Upravit finanční podmínky"
            onClick={() => onEditStep(3)}
          >
            Upravit
          </Button>
        </div>
      </Card>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={onBack} disabled={isSubmitting}>
          Zpět
        </Button>
        <Button type="button" onClick={onSubmit} disabled={isSubmitting}>
          {isSubmitting ? "Ukládáme…" : "Uložit smlouvu"}
        </Button>
      </div>
    </div>
  );
}
