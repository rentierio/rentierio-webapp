import type { ContractStatus, ContractTemporalState } from "@/api/rentalContracts";
import type { StatusTone } from "@/components/ui/StatusBadge";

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

/**
 * Formats a `YYYY-MM-DD` date string (the wire format for every contract
 * date field) as a Czech "D. M. RRRR" string, entirely through string
 * splitting — never through a `Date` object, which would risk shifting the
 * day when the runtime's local timezone has a negative UTC offset from
 * parsing a date-only string as UTC midnight.
 */
export function formatIsoDate(isoDate: string): string {
  const [year, month, day] = isoDate.split("-");
  if (!year || !month || !day) {
    return isoDate;
  }
  return `${Number(day)}. ${Number(month)}. ${year}`;
}

/** "D. M. RRRR – D. M. RRRR", or "– neurčito" for an indefinite contract
 * (`endsOn === null`) — never displayed as a blank dash pair. */
export function formatContractPeriod(startsOn: string, endsOn: string | null): string {
  const end = endsOn ? formatIsoDate(endsOn) : "neurčito";
  return `${formatIsoDate(startsOn)} – ${end}`;
}
