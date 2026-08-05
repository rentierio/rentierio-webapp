import { useEffect, useState } from "react";

import { useNavigate } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/properties";
import { useCreateProperty } from "@/api/useCreateProperty";
import { Alert } from "@/components/ui/Alert";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { PageHeading } from "@/components/ui/PageHeading";
import { Stepper } from "@/components/ui/Stepper";
import { StepAddress } from "@/components/properties/wizard/StepAddress";
import { StepBasicInfo } from "@/components/properties/wizard/StepBasicInfo";
import { StepReview } from "@/components/properties/wizard/StepReview";
import { StepUnitCount } from "@/components/properties/wizard/StepUnitCount";
import { StepUnits } from "@/components/properties/wizard/StepUnits";
import type {
  AddressValues,
  BasicInfoValues,
  UnitCountValues,
  UnitDraft,
  WizardStepIndex,
} from "@/components/properties/wizard/wizardModel";
import {
  createDefaultUnit,
  DEFAULT_ADDRESS,
  DEFAULT_BASIC_INFO,
  DEFAULT_UNIT_COUNT,
  fieldLabel,
  isPristineUnit,
  stepForField,
  toPropertyInput,
  toUnitInput,
  WIZARD_STEP_LABELS,
} from "@/components/properties/wizard/wizardModel";

function describeSubmitError(error: ApiRequestError): string {
  if (error.code === "validation_failed" && error.fields && error.fields.length > 0) {
    return `Zkontrolujte prosím tato pole: ${error.fields.map((field) => fieldLabel(field.field)).join(", ")}.`;
  }
  if (error.code === "duplicate_unit_name") {
    return "Název jednotky se v této nemovitosti již používá.";
  }
  return "Nemovitost se nepodařilo uložit. Zkuste to prosím znovu.";
}

export function PropertyWizardPage() {
  const navigate = useNavigate();
  const createProperty = useCreateProperty();

  const [step, setStep] = useState<WizardStepIndex>(0);
  const [basicInfo, setBasicInfo] = useState<BasicInfoValues>(DEFAULT_BASIC_INFO);
  const [address, setAddress] = useState<AddressValues>(DEFAULT_ADDRESS);
  const [unitCount, setUnitCount] = useState<UnitCountValues>(DEFAULT_UNIT_COUNT);
  const [units, setUnits] = useState<UnitDraft[]>([]);
  const [submitError, setSubmitError] = useState<ApiRequestError | null>(null);
  const [pendingCountChange, setPendingCountChange] = useState<{
    values: UnitCountValues;
    newCount: number;
  } | null>(null);
  const [showCancelConfirm, setShowCancelConfirm] = useState(false);
  // Set once the first step is successfully submitted (which requires a
  // non-blank name) and never cleared — tracks "has the user entered
  // anything worth not losing" across the whole session, independent of
  // which step they've since navigated back to. Deriving this from the
  // *current* step index instead would wrongly read as "nothing to lose"
  // after going back to step 0. Persistent drafts are explicitly out of
  // scope for this PR — this is only a warning, not a recovery mechanism,
  // and never writes to storage.
  const [hasEnteredData, setHasEnteredData] = useState(false);
  const hasUnsavedChanges = hasEnteredData || units.length > 0;

  useEffect(() => {
    if (!hasUnsavedChanges) {
      return;
    }
    function handleBeforeUnload(event: BeforeUnloadEvent) {
      event.preventDefault();
      // Legacy but still required for Chrome to show its native prompt.
      event.returnValue = "";
    }
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => window.removeEventListener("beforeunload", handleBeforeUnload);
  }, [hasUnsavedChanges]);

  function handleCancelClick() {
    if (hasUnsavedChanges) {
      setShowCancelConfirm(true);
    } else {
      void navigate({ to: "/app/properties" });
    }
  }

  function handleBasicInfoNext(values: BasicInfoValues) {
    setBasicInfo(values);
    setHasEnteredData(true);
    setStep(1);
  }

  function handleAddressBack(values: AddressValues) {
    setAddress(values);
    setStep(0);
  }

  function handleAddressNext(values: AddressValues) {
    setAddress(values);
    setStep(2);
  }

  function handleUnitCountBack(values: UnitCountValues) {
    setUnitCount(values);
    setStep(1);
  }

  function applyUnitCountChange(values: UnitCountValues, newCount: number) {
    setUnitCount(values);
    setUnits((previous) => {
      const next = previous.slice(0, newCount);
      for (let index = next.length; index < newCount; index += 1) {
        next.push(createDefaultUnit(index));
      }
      return next;
    });
    setStep(3);
  }

  function handleUnitCountNext(values: UnitCountValues) {
    const newCount = values.mode === "later" ? 0 : values.count;
    if (newCount < units.length) {
      const removedUnits = units.slice(newCount);
      const anyConfigured = removedUnits.some(
        (unit, offset) => !isPristineUnit(unit, newCount + offset),
      );
      if (anyConfigured) {
        setPendingCountChange({ values, newCount });
        return;
      }
    }
    applyUnitCountChange(values, newCount);
  }

  // Step 3 can change how many units there are (add/remove), independent
  // of step 2's count control — keep unitCount in sync with the real
  // array so re-visiting step 2 shows the actual count instead of a stale
  // one, which would otherwise silently drop newly-added units (or
  // trigger a baffling "decrease" confirmation) the next time the count
  // step is submitted unchanged.
  function syncUnitCountToUnits(currentUnits: UnitDraft[]) {
    setUnitCount({
      mode: currentUnits.length > 0 ? "count" : "later",
      count: currentUnits.length,
    });
  }

  function handleUnitsBack(values: UnitDraft[]) {
    setUnits(values);
    syncUnitCountToUnits(values);
    setStep(2);
  }

  function handleUnitsNext(values: UnitDraft[]) {
    setUnits(values);
    syncUnitCountToUnits(values);
    setStep(4);
  }

  async function handleFinalSubmit() {
    setSubmitError(null);
    try {
      const created = await createProperty.mutateAsync({
        property: toPropertyInput(basicInfo, address),
        units: units.map(toUnitInput),
      });
      void navigate({
        to: "/app/properties/$propertyId",
        params: { propertyId: created.id },
        search: { created: true },
      });
    } catch (error) {
      if (error instanceof ApiRequestError) {
        setSubmitError(error);
        if (error.code === "validation_failed" && error.fields && error.fields.length > 0) {
          const targetStep = Math.min(...error.fields.map((field) => stepForField(field.field)));
          setStep(targetStep as WizardStepIndex);
        }
      } else {
        setSubmitError(
          new ApiRequestError("unknown_error", "Nemovitost se nepodařilo uložit.", 0),
        );
      }
    }
  }

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-6">
      <PageHeading
        title="Nová nemovitost"
        description="Průvodce vás provede vytvořením nemovitosti a jejích jednotek."
      />
      <Stepper steps={[...WIZARD_STEP_LABELS]} currentStepIndex={step} />

      {submitError && step !== 4 ? (
        <Alert tone="warning" title="Uložení se nezdařilo">
          {describeSubmitError(submitError)}
        </Alert>
      ) : null}

      {step === 0 ? (
        <StepBasicInfo
          defaultValues={basicInfo}
          onNext={handleBasicInfoNext}
          onCancel={handleCancelClick}
        />
      ) : null}
      {step === 1 ? (
        <StepAddress
          defaultValues={address}
          onNext={handleAddressNext}
          onBack={handleAddressBack}
        />
      ) : null}
      {step === 2 ? (
        <StepUnitCount
          defaultValues={unitCount}
          onNext={handleUnitCountNext}
          onBack={handleUnitCountBack}
        />
      ) : null}
      {step === 3 ? (
        <StepUnits defaultValues={units} onNext={handleUnitsNext} onBack={handleUnitsBack} />
      ) : null}
      {step === 4 ? (
        <StepReview
          basicInfo={basicInfo}
          address={address}
          units={units}
          isSubmitting={createProperty.isPending}
          submitErrorMessage={submitError ? describeSubmitError(submitError) : null}
          onEditStep={(target) => setStep(target)}
          onBack={() => setStep(3)}
          onSubmit={() => void handleFinalSubmit()}
        />
      ) : null}

      <ConfirmDialog
        open={pendingCountChange !== null}
        title="Snížit počet jednotek?"
        confirmLabel="Ano, snížit počet"
        confirmingLabel="Upravujeme…"
        isConfirming={false}
        onConfirm={() => {
          if (pendingCountChange) {
            applyUnitCountChange(pendingCountChange.values, pendingCountChange.newCount);
          }
          setPendingCountChange(null);
        }}
        onCancel={() => setPendingCountChange(null)}
      >
        Snížením počtu jednotek se odstraní již nakonfigurované jednotky na konci seznamu. Tuto
        akci nelze vrátit zpět.
      </ConfirmDialog>

      <ConfirmDialog
        open={showCancelConfirm}
        title="Opustit průvodce?"
        confirmLabel="Opustit bez uložení"
        confirmingLabel="Opouštíme…"
        isConfirming={false}
        onConfirm={() => void navigate({ to: "/app/properties" })}
        onCancel={() => setShowCancelConfirm(false)}
      >
        Zadané údaje nebyly uloženy a budou ztraceny.
      </ConfirmDialog>
    </div>
  );
}
