import { useEffect, useState } from "react";

import { ApiRequestError } from "@/api/http";
import type { ContractSummary } from "@/api/rentalContracts";
import { useCreateContract } from "@/api/useCreateContract";
import { Alert } from "@/components/ui/Alert";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { PageHeading } from "@/components/ui/PageHeading";
import { Stepper } from "@/components/ui/Stepper";
import { StepContractFinancial } from "@/components/contracts/wizard/StepContractFinancial";
import { StepContractPeriod } from "@/components/contracts/wizard/StepContractPeriod";
import { StepContractReview } from "@/components/contracts/wizard/StepContractReview";
import { StepContractTenants } from "@/components/contracts/wizard/StepContractTenants";
import { StepContractUnit } from "@/components/contracts/wizard/StepContractUnit";
import type {
  ContractWizardStepIndex,
  FinancialStepValues,
  PeriodStepValues,
  TenantFormRow,
  UnitStepValues,
} from "@/components/contracts/wizard/contractWizardModel";
import {
  blankTenantFormRow,
  DEFAULT_FINANCIAL_STEP,
  DEFAULT_PERIOD_STEP,
  DEFAULT_UNIT_STEP,
  fieldLabel,
  formRowsToTenantDrafts,
  stepForField,
  toCreateContractRequest,
} from "@/components/contracts/wizard/contractWizardModel";

const WIZARD_STEP_LABELS = ["Jednotka", "Nájemníci", "Doba nájmu", "Finanční podmínky", "Kontrola a uložení"];

function describeSubmitError(error: ApiRequestError): string {
  if (error.code === "validation_failed" && error.fields && error.fields.length > 0) {
    return `Zkontrolujte prosím tato pole: ${error.fields.map((field) => fieldLabel(field.field)).join(", ")}.`;
  }
  if (error.code === "contract_period_conflict") {
    return "Zvolené období se překrývá s jinou smlouvou na této jednotce.";
  }
  if (error.code === "unit_archived") {
    return "Vybraná jednotka je archivovaná a nelze k ní sjednat smlouvu.";
  }
  if (error.code === "property_archived") {
    return "Nemovitost vybrané jednotky je archivovaná.";
  }
  if (error.code === "person_archived") {
    return "Jednoho z vybraných nájemníků nelze použít, protože je archivovaný.";
  }
  if (error.code === "invalid_contract_parties") {
    return "Zkontrolujte prosím seznam nájemníků.";
  }
  return "Smlouvu se nepodařilo uložit. Zkuste to prosím znovu.";
}

/** The shared 5-step rental-contract wizard (Unit → Tenants → Period →
 * Financial → Review), used both standalone (`/app/contracts/new`) and
 * pre-scoped to a unit (`/app/units/:unitId/contracts/new`). When
 * `fixedUnit` is given, the wizard starts on the tenants step instead of
 * the unit step — but the unit step is still mounted underneath it (its
 * "Zpět" target), pre-filled with `fixedUnit`, so the user can still
 * change the unit without losing anything already entered. */
export function ContractWizard({
  fixedUnit,
  onCancel,
  onCreated,
}: {
  fixedUnit?: UnitStepValues;
  onCancel: () => void;
  onCreated: (created: ContractSummary) => void;
}) {
  const createContract = useCreateContract();

  const [step, setStep] = useState<ContractWizardStepIndex>(fixedUnit ? 1 : 0);
  const [unit, setUnit] = useState<UnitStepValues>(fixedUnit ?? DEFAULT_UNIT_STEP);
  const [tenants, setTenants] = useState<TenantFormRow[]>([blankTenantFormRow(true)]);
  const [period, setPeriod] = useState<PeriodStepValues>(DEFAULT_PERIOD_STEP);
  const [financial, setFinancial] = useState<FinancialStepValues>(DEFAULT_FINANCIAL_STEP);
  const [submitError, setSubmitError] = useState<ApiRequestError | null>(null);
  const [showCancelConfirm, setShowCancelConfirm] = useState(false);
  const [hasEnteredData, setHasEnteredData] = useState(fixedUnit !== undefined);

  useEffect(() => {
    if (!hasEnteredData) {
      return;
    }
    function handleBeforeUnload(event: BeforeUnloadEvent) {
      event.preventDefault();
      event.returnValue = "";
    }
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => window.removeEventListener("beforeunload", handleBeforeUnload);
  }, [hasEnteredData]);

  function handleCancelClick() {
    if (hasEnteredData) {
      setShowCancelConfirm(true);
    } else {
      onCancel();
    }
  }

  async function handleFinalSubmit() {
    setSubmitError(null);
    try {
      const request = toCreateContractRequest(unit, formRowsToTenantDrafts(tenants), period, financial);
      const created = await createContract.mutateAsync(request);
      onCreated(created);
    } catch (error) {
      if (error instanceof ApiRequestError) {
        setSubmitError(error);
        if (error.code === "validation_failed" && error.fields && error.fields.length > 0) {
          const targetStep = Math.min(...error.fields.map((field) => stepForField(field.field)));
          setStep(targetStep as ContractWizardStepIndex);
        } else if (error.code === "contract_period_conflict") {
          setStep(2);
        } else if (error.code === "invalid_contract_parties" || error.code === "person_archived") {
          setStep(1);
        } else if (error.code === "unit_archived" || error.code === "property_archived") {
          setStep(0);
        }
      } else {
        setSubmitError(new ApiRequestError("unknown_error", "Smlouvu se nepodařilo uložit.", 0));
      }
    }
  }

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-6">
      <PageHeading
        title="Nová nájemní smlouva"
        description="Průvodce vás provede sjednáním nájemní smlouvy k vybrané jednotce."
      />
      <Stepper steps={WIZARD_STEP_LABELS} currentStepIndex={step} />

      {submitError && step !== 4 ? (
        <Alert tone="warning" title="Uložení se nezdařilo">
          {describeSubmitError(submitError)}
        </Alert>
      ) : null}

      {step === 0 ? (
        <StepContractUnit
          defaultValues={unit}
          onNext={(values) => {
            setUnit(values);
            setHasEnteredData(true);
            setStep(1);
          }}
          onCancel={handleCancelClick}
        />
      ) : null}
      {step === 1 ? (
        <StepContractTenants
          defaultValues={tenants}
          onNext={(values) => {
            setTenants(values);
            setHasEnteredData(true);
            setStep(2);
          }}
          onBack={(values) => {
            setTenants(values);
            setStep(0);
          }}
        />
      ) : null}
      {step === 2 ? (
        <StepContractPeriod
          defaultValues={period}
          onNext={(values) => {
            setPeriod(values);
            setStep(3);
          }}
          onBack={(values) => {
            setPeriod(values);
            setStep(1);
          }}
        />
      ) : null}
      {step === 3 ? (
        <StepContractFinancial
          defaultValues={financial}
          onNext={(values) => {
            setFinancial(values);
            setStep(4);
          }}
          onBack={(values) => {
            setFinancial(values);
            setStep(2);
          }}
        />
      ) : null}
      {step === 4 ? (
        <StepContractReview
          unit={unit}
          tenants={tenants}
          period={period}
          financial={financial}
          isSubmitting={createContract.isPending}
          submitErrorMessage={submitError ? describeSubmitError(submitError) : null}
          onEditStep={(target) => setStep(target)}
          onBack={() => setStep(3)}
          onSubmit={() => void handleFinalSubmit()}
        />
      ) : null}

      <ConfirmDialog
        open={showCancelConfirm}
        title="Opustit průvodce?"
        confirmLabel="Opustit bez uložení"
        confirmingLabel="Opouštíme…"
        isConfirming={false}
        onConfirm={onCancel}
        onCancel={() => setShowCancelConfirm(false)}
      >
        Zadané údaje nebyly uloženy a budou ztraceny.
      </ConfirmDialog>
    </div>
  );
}
