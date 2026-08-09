import type { ContractSummary } from "@/api/rentalContracts";
import { ENDING_SOON_WITHIN_DAYS, isCurrentlyOccupying } from "@/components/contracts/contractOptions";
import { daysUntilIsoDate } from "@/lib/date";

/** The contracts list's own state filter — the backend's `ContractListFilter`
 * minus `"all"` (this page always fetches `filter=all` and does its own
 * client-side filtering/pagination, since it needs multi-select on both
 * property and state at once, and the backend endpoint only accepts one
 * state value; see CLAUDE.md's note on this trade-off). */
export type ContractStateFilter = "current" | "upcoming" | "historical" | "cancelled";

export const STATE_FILTER_VALUES: ContractStateFilter[] = ["current", "upcoming", "historical", "cancelled"];

export const STATE_FILTER_LABELS: Record<ContractStateFilter, string> = {
  current: "Aktuální",
  upcoming: "Nadcházející",
  historical: "Historické",
  cancelled: "Zrušené",
};

/** Which of the four state buckets `contract` falls into — mirrors the
 * backend's own `db::rental_contracts::ContractListFilter` clauses exactly
 * (`current` = `isCurrentlyOccupying`; `upcoming` = `temporalState ===
 * "upcoming"`; `historical` = a natural `ended` expiry or an
 * already-passed `terminatedOn`; `cancelled` = `temporalState ===
 * "cancelled"`) — every contract falls into exactly one bucket, the same
 * way `temporalState` itself is a single, mutually exclusive value. */
export function contractStateFilterFor(contract: ContractSummary, today: string): ContractStateFilter {
  switch (contract.temporalState) {
    case "cancelled":
      return "cancelled";
    case "upcoming":
      return "upcoming";
    case "ended":
      return "historical";
    case "active":
      return "current";
    case "terminated":
      return contract.terminatedOn !== null && contract.terminatedOn >= today ? "current" : "historical";
  }
}

export interface ContractsListFilterState {
  properties: string[];
  states: ContractStateFilter[];
}

/** An empty `properties`/`states` list means "no restriction" on that
 * dimension — not "match nothing". */
export function filterContracts(
  contracts: ContractSummary[],
  filters: ContractsListFilterState,
  today: string,
): ContractSummary[] {
  return contracts.filter((contract) => {
    if (filters.properties.length > 0 && !filters.properties.includes(contract.propertyName)) {
      return false;
    }
    if (filters.states.length > 0 && !filters.states.includes(contractStateFilterFor(contract, today))) {
      return false;
    }
    return true;
  });
}

export interface FilterOption {
  value: string;
  label: string;
  count: number;
}

/** Distinct property names across the *full, unfiltered* contract list,
 * alphabetically sorted, each with how many contracts (again, unfiltered
 * by either dimension) belong to it — a facet's own count never shrinks
 * just because the other filter is currently narrowing the visible rows,
 * matching how the state filter's counts behave below. */
export function propertyFilterOptions(contracts: ContractSummary[]): FilterOption[] {
  const counts = new Map<string, number>();
  for (const contract of contracts) {
    counts.set(contract.propertyName, (counts.get(contract.propertyName) ?? 0) + 1);
  }
  return Array.from(counts.entries())
    .map(([value, count]) => ({ value, label: value, count }))
    .sort((a, b) => a.label.localeCompare(b.label, "cs"));
}

export function stateFilterOptions(contracts: ContractSummary[], today: string): FilterOption[] {
  const counts: Record<ContractStateFilter, number> = { current: 0, upcoming: 0, historical: 0, cancelled: 0 };
  for (const contract of contracts) {
    counts[contractStateFilterFor(contract, today)] += 1;
  }
  return STATE_FILTER_VALUES.map((value) => ({
    value,
    label: STATE_FILTER_LABELS[value],
    count: counts[value],
  }));
}

export const PAGE_SIZE_OPTIONS = [10, 25, 50] as const;
export const DEFAULT_PAGE_SIZE = 10;

export interface PaginationResult<T> {
  items: T[];
  page: number;
  pageSize: number;
  totalItems: number;
  totalPages: number;
}

/** Slices `items` for `page` (1-indexed), clamping to the valid range —
 * shrinking the result set (a new filter, or a smaller page size) never
 * leaves `page` pointing past the last page. */
export function paginate<T>(items: T[], page: number, pageSize: number): PaginationResult<T> {
  const totalItems = items.length;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const clampedPage = Math.min(Math.max(1, page), totalPages);
  const start = (clampedPage - 1) * pageSize;
  return {
    items: items.slice(start, start + pageSize),
    page: clampedPage,
    pageSize,
    totalItems,
    totalPages,
  };
}

/** Every currently-occupied contract whose own `endsOn` (never
 * `terminatedOn` — a `terminated` contract's own wind-down is already
 * flagged by the status dot, not this banner) falls within
 * `ENDING_SOON_WITHIN_DAYS`, soonest first. */
export function contractsEndingSoon(contracts: ContractSummary[], today: string): ContractSummary[] {
  return contracts
    .filter(
      (contract) =>
        isCurrentlyOccupying(contract, today) &&
        contract.endsOn !== null &&
        daysUntilIsoDate(contract.endsOn, today) >= 0 &&
        daysUntilIsoDate(contract.endsOn, today) <= ENDING_SOON_WITHIN_DAYS,
    )
    .sort((a, b) => (a.endsOn as string).localeCompare(b.endsOn as string));
}
