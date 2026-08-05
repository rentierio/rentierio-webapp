import type { CreateContractRequest, PartyInput } from "@/api/rentalContracts";
import { BLANK_PERSON_DRAFT, toPersonInput } from "@/components/people/personModel";
import type { PersonDraft } from "@/components/people/personModel";
import { parseMoneyToMinor } from "@/lib/money";

// Only CZK is exposed in the frontend for now — see
// crates/domain/src/rental_contract.rs's SUPPORTED_CURRENCY_CODES doc
// comment; the wire format is currency-agnostic and ready for more.
export const CONTRACT_CURRENCY_CODE = "CZK";

export interface UnitStepValues {
  propertyId: string;
  unitId: string;
  propertyName: string;
  unitName: string;
}

export const DEFAULT_UNIT_STEP: UnitStepValues = {
  propertyId: "",
  unitId: "",
  propertyName: "",
  unitName: "",
};

/** One tenant, in the shape the final request needs: either a reference to
 * an existing active person, or a brand-new person's full fields — mirrors
 * the API's `PartyInput` tagged union (see `api/rentalContracts.ts`), but
 * keeps the "new" person's fields as a string-based `PersonDraft` until
 * submission, like every other wizard step in this app. */
export type TenantDraft =
  | { type: "existing"; personId: string; isPrimaryContact: boolean }
  | { type: "new"; person: PersonDraft; isPrimaryContact: boolean };

/**
 * One tenant row as edited by the wizard's tenant step form. Deliberately
 * NOT a discriminated union like `TenantDraft` (every field always
 * present, `type` just says which ones are currently in use) — react-hook-
 * form's path typing for `register`/`useFieldArray` does not reliably
 * support a discriminated union inside an array (a field only present on
 * one variant can't be given a single resolvable path type), so the form
 * itself operates on this flat shape and `formRowsToTenantDrafts`/
 * `tenantDraftsToFormRows` convert at the boundary.
 */
export interface TenantFormRow {
  type: "existing" | "new";
  personId: string;
  person: PersonDraft;
  isPrimaryContact: boolean;
}

export function blankTenantFormRow(isPrimaryContact: boolean): TenantFormRow {
  return { type: "new", personId: "", person: BLANK_PERSON_DRAFT, isPrimaryContact };
}

export function tenantDraftsToFormRows(tenants: TenantDraft[]): TenantFormRow[] {
  return tenants.map((tenant) =>
    tenant.type === "existing"
      ? {
          type: "existing",
          personId: tenant.personId,
          person: BLANK_PERSON_DRAFT,
          isPrimaryContact: tenant.isPrimaryContact,
        }
      : {
          type: "new",
          personId: "",
          person: tenant.person,
          isPrimaryContact: tenant.isPrimaryContact,
        },
  );
}

export function formRowsToTenantDrafts(rows: TenantFormRow[]): TenantDraft[] {
  return rows.map((row) =>
    row.type === "existing"
      ? { type: "existing", personId: row.personId, isPrimaryContact: row.isPrimaryContact }
      : { type: "new", person: row.person, isPrimaryContact: row.isPrimaryContact },
  );
}

export interface PeriodStepValues {
  contractNumber: string;
  startsOn: string;
  isIndefinite: boolean;
  endsOn: string;
}

export const DEFAULT_PERIOD_STEP: PeriodStepValues = {
  contractNumber: "",
  startsOn: "",
  isIndefinite: false,
  endsOn: "",
};

export interface FinancialStepValues {
  monthlyRentAmount: string;
  requiredDepositAmount: string;
  paymentDueDay: string;
  note: string;
}

export const DEFAULT_FINANCIAL_STEP: FinancialStepValues = {
  monthlyRentAmount: "",
  requiredDepositAmount: "0",
  paymentDueDay: "1",
  note: "",
};

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

function toPartyInput(tenant: TenantDraft): PartyInput {
  if (tenant.type === "existing") {
    return {
      type: "existing",
      personId: tenant.personId,
      isPrimaryContact: tenant.isPrimaryContact,
    };
  }
  return {
    type: "new",
    person: toPersonInput(tenant.person),
    isPrimaryContact: tenant.isPrimaryContact,
  };
}

/** Assembles the wizard's collected step values into the flat request body
 * `POST /rental-contracts` expects. Amounts are parsed through
 * `parseMoneyToMinor` (never `parseFloat`), so a validated wizard state is
 * assumed here — an unparsable amount only reaches this function if the
 * financial step's own schema validation was bypassed. */
export function toCreateContractRequest(
  unit: UnitStepValues,
  tenants: TenantDraft[],
  period: PeriodStepValues,
  financial: FinancialStepValues,
): CreateContractRequest {
  const monthlyRentAmountMinor = parseMoneyToMinor(financial.monthlyRentAmount);
  const requiredDepositAmountMinor = parseMoneyToMinor(financial.requiredDepositAmount);
  return {
    unitId: unit.unitId,
    contractNumber: blankToNull(period.contractNumber),
    startsOn: period.startsOn,
    endsOn: period.isIndefinite ? null : period.endsOn,
    monthlyRentAmountMinor: monthlyRentAmountMinor ?? 0,
    currencyCode: CONTRACT_CURRENCY_CODE,
    paymentDueDay: Number.parseInt(financial.paymentDueDay, 10) || 0,
    requiredDepositAmountMinor: requiredDepositAmountMinor ?? 0,
    note: blankToNull(financial.note),
    parties: tenants.map(toPartyInput),
  };
}

/** Maps a backend validation field name (e.g. "monthlyRentAmountMinor",
 * "parties[1].person.firstName") back to the wizard step that collects it,
 * mirroring the property wizard's `stepForField` — see
 * `components/properties/wizard/wizardModel.ts`. */
export type ContractWizardStepIndex = 0 | 1 | 2 | 3 | 4;

export function stepForField(field: string): ContractWizardStepIndex {
  if (field === "unitId") {
    return 0;
  }
  if (field === "parties" || field.startsWith("parties[")) {
    return 1;
  }
  if (field === "contractNumber" || field === "startsOn" || field === "endsOn") {
    return 2;
  }
  if (
    field === "monthlyRentAmountMinor" ||
    field === "requiredDepositAmountMinor" ||
    field === "currencyCode" ||
    field === "paymentDueDay" ||
    field === "note"
  ) {
    return 3;
  }
  return 0;
}

const FIELD_LABELS: Record<string, string> = {
  unitId: "Jednotka",
  parties: "Nájemníci",
  contractNumber: "Číslo smlouvy",
  startsOn: "Datum zahájení",
  endsOn: "Datum ukončení",
  monthlyRentAmountMinor: "Měsíční nájemné",
  requiredDepositAmountMinor: "Vratná kauce",
  paymentDueDay: "Den splatnosti",
  note: "Poznámka",
};

export function fieldLabel(field: string): string {
  const partyMatch = /^parties\[(\d+)\]\.person\.(.+)$/.exec(field);
  if (partyMatch) {
    const [, index] = partyMatch;
    return `Nájemník ${Number(index) + 1}`;
  }
  return FIELD_LABELS[field] ?? field;
}
