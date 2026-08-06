import type { ContractStatus, ContractSummary, ContractTemporalState } from "@/api/rentalContracts";
import type { StatusTone } from "@/components/ui/StatusBadge";
import { formatIsoDate } from "@/lib/date";

export const CONTRACT_STATUS_LABELS: Record<ContractStatus, string> = {
  confirmed: "Potvrzená",
  cancelled: "Zrušená",
  terminated: "Ukončená",
};

export const TEMPORAL_STATE_LABELS: Record<ContractTemporalState, string> = {
  upcoming: "Nadcházející",
  active: "Aktivní",
  ended: "Ukončená",
  terminated: "Předčasně ukončená",
  cancelled: "Zrušená",
};

export const TEMPORAL_STATE_TONES: Record<ContractTemporalState, StatusTone> = {
  upcoming: "neutral",
  active: "positive",
  ended: "neutral",
  terminated: "warning",
  cancelled: "neutral",
};

/** "D. M. RRRR – D. M. RRRR", or "– neurčito" for an indefinite contract
 * (`endsOn === null`) — never displayed as a blank dash pair. */
export function formatContractPeriod(startsOn: string, endsOn: string | null): string {
  const end = endsOn ? formatIsoDate(endsOn) : "neurčito";
  return `${formatIsoDate(startsOn)} – ${end}`;
}

/**
 * Whether `contract` occupies its unit *today* — deliberately NOT the same
 * question as `contract.temporalState === "active"`. A `terminated`
 * contract whose `terminatedOn` is still in the future (the tenant gave
 * notice but hasn't moved out yet) still occupies the unit today, exactly
 * like the backend's own occupancy definition
 * (`db::rental_contracts::unit_has_current_or_future_contract`,
 * `list_current_units_for_persons`) — using only `temporalState` here
 * would make the unit detail page claim "vacant" for a unit the people
 * list still shows as this person's current unit, and that the archive
 * action and a new contract's overlap check both still treat as occupied.
 * `today` is a `YYYY-MM-DD` string (see `lib/date.ts`'s `todayIsoDate`) so
 * this can compare directly against the contract's own date strings.
 */
export function isCurrentlyOccupying(contract: ContractSummary, today: string): boolean {
  if (contract.temporalState === "active") {
    return true;
  }
  return (
    contract.status === "terminated" &&
    contract.startsOn <= today &&
    contract.terminatedOn !== null &&
    contract.terminatedOn >= today
  );
}
