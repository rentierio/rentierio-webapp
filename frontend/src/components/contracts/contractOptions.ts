import type { ContractStatus, ContractTemporalState } from "@/api/rentalContracts";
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
