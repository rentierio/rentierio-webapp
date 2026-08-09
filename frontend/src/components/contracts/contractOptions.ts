import type { ContractStatus, ContractSummary, ContractTemporalState } from "@/api/rentalContracts";
import type { StatusTone } from "@/components/ui/StatusBadge";
import { daysUntilIsoDate, formatIsoDate } from "@/lib/date";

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

/** A contract's own end date counts as "ending soon" once it's this many
 * days away or fewer — used by the contracts list's row status dot, its
 * "Doba nájmu" column, and the ending-soon banner above the table, so all
 * three agree on the same threshold. */
export const ENDING_SOON_WITHIN_DAYS = 30;

export type ContractDotTone = "emerald" | "amber" | "red" | "slate";

/** Tailwind's own `emerald-600`/`amber-600`/`red-600`/`slate-400` — no new
 * colors, just naming the four this list's status dot already needs. */
export const CONTRACT_DOT_TONE_CLASSES: Record<ContractDotTone, string> = {
  emerald: "bg-emerald-600",
  amber: "bg-amber-600",
  red: "bg-red-600",
  slate: "bg-slate-400",
};

/** The contracts list's row status dot color — a coarser signal than
 * `temporalState` alone: a `terminated` contract with a future
 * `terminatedOn` still occupies its unit (see `isCurrentlyOccupying`), so
 * it reads as "ending soon" (amber) rather than "already over" (red), and
 * an `active` contract's own `endsOn` approaching within
 * `ENDING_SOON_WITHIN_DAYS` gets the same amber treatment a natural lease
 * end deserves. */
export function contractDotTone(contract: ContractSummary, today: string): ContractDotTone {
  if (contract.temporalState === "upcoming" || contract.temporalState === "cancelled") {
    return "slate";
  }
  if (contract.temporalState === "ended") {
    return "red";
  }
  if (contract.temporalState === "terminated") {
    return contract.terminatedOn !== null && contract.terminatedOn >= today ? "amber" : "red";
  }
  // active
  if (contract.endsOn !== null && daysUntilIsoDate(contract.endsOn, today) <= ENDING_SOON_WITHIN_DAYS) {
    return "amber";
  }
  return "emerald";
}

/** The status dot's accessible name — the dot is never the only carrier of
 * this information (the "Doba nájmu" column always has its own text too),
 * but it still needs its own `title`/`aria-label` rather than relying on
 * color alone. */
export function contractDotAriaLabel(contract: ContractSummary, today: string): string {
  const tone = contractDotTone(contract, today);
  if (tone === "slate") {
    return "Nájem zatím neběží";
  }
  if (tone === "red") {
    return "Nájem už skončil";
  }
  if (tone === "amber") {
    const endDate = contract.temporalState === "terminated" ? contract.terminatedOn : contract.endsOn;
    const days = endDate !== null ? daysUntilIsoDate(endDate, today) : null;
    return days !== null ? `Nájem končí za ${pluralizeDays(days)}` : "Aktivní nájem";
  }
  return "Aktivní nájem";
}

/** Czech "1 den"/"2 dny"/"5 dnů" agreement — shared by the status dot's own
 * label, the "Doba nájmu" column, and the ending-soon banner so they never
 * phrase the same day count three different ways. */
export function pluralizeDays(count: number): string {
  const n = Math.abs(count);
  if (n === 1) {
    return "1 den";
  }
  if (n >= 2 && n <= 4) {
    return `${n} dny`;
  }
  return `${n} dnů`;
}

function pluralizeMonths(count: number): string {
  const n = Math.abs(count);
  if (n === 1) {
    return "1 měsíc";
  }
  if (n >= 2 && n <= 4) {
    return `${n} měsíce`;
  }
  return `${n} měsíců`;
}

export interface ContractDurationSummary {
  text: string;
  isEndingSoon: boolean;
}

/** The "Doba nájmu" column's second line — a relative, human read on top of
 * `formatContractPeriod`'s own absolute dates. Days once a contract is
 * within `ENDING_SOON_WITHIN_DAYS` of ending (matching the status dot's own
 * threshold and wording), months otherwise — a "12 months left" style
 * estimate is a friendlier everyday unit than "365 days left" for anything
 * further out, and doesn't need calendar-exact precision the way the
 * amber/30-day threshold itself does. */
export function contractDurationSummary(contract: ContractSummary, today: string): ContractDurationSummary {
  if (contract.temporalState === "cancelled") {
    return { text: "zrušeno", isEndingSoon: false };
  }
  if (contract.temporalState === "upcoming") {
    return { text: `začíná za ${pluralizeDays(daysUntilIsoDate(contract.startsOn, today))}`, isEndingSoon: false };
  }
  if (contract.temporalState === "ended") {
    return { text: `ukončeno ${formatIsoDate(contract.endsOn as string)}`, isEndingSoon: false };
  }
  if (contract.temporalState === "terminated") {
    if (contract.terminatedOn === null || contract.terminatedOn < today) {
      return { text: `ukončeno ${formatIsoDate(contract.terminatedOn as string)}`, isEndingSoon: false };
    }
    const days = daysUntilIsoDate(contract.terminatedOn, today);
    return {
      text: `zbývá ${pluralizeDays(days)}`,
      isEndingSoon: days <= ENDING_SOON_WITHIN_DAYS,
    };
  }
  // active
  if (contract.endsOn === null) {
    return { text: "na dobu neurčitou", isEndingSoon: false };
  }
  const days = daysUntilIsoDate(contract.endsOn, today);
  if (days <= ENDING_SOON_WITHIN_DAYS) {
    return { text: `zbývá ${pluralizeDays(days)}`, isEndingSoon: true };
  }
  return { text: `zbývá ${pluralizeMonths(Math.round(days / 30))}`, isEndingSoon: false };
}
