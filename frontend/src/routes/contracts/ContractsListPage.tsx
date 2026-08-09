import { useEffect, useRef, useState } from "react";

import { Link, useNavigate, useSearch } from "@tanstack/react-router";

import { useContracts } from "@/api/useContracts";
import type { ContractSummary } from "@/api/rentalContracts";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { EmptyState } from "@/components/ui/EmptyState";
import {
  CONTRACT_DOT_TONE_CLASSES,
  contractDotAriaLabel,
  contractDotTone,
  contractDurationSummary,
  formatContractPeriod,
  isCurrentlyOccupying,
  pluralizeDays,
} from "@/components/contracts/contractOptions";
import type { ContractsListSearch } from "@/router";
import type { ContractStateFilter, FilterOption } from "@/routes/contracts/contractsListFilters";
import {
  PAGE_SIZE_OPTIONS,
  DEFAULT_PAGE_SIZE,
  contractsEndingSoon,
  filterContracts,
  paginate,
  propertyFilterOptions,
  stateFilterOptions,
} from "@/routes/contracts/contractsListFilters";
import { cn } from "@/lib/cn";
import { daysUntilIsoDate, formatIsoDate, todayIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

function pluralizeCurrentLeases(count: number): string {
  if (count === 1) {
    return "1 aktuální nájem";
  }
  if (count >= 2 && count <= 4) {
    return `${count} aktuální nájmy`;
  }
  return `${count} aktuálních nájmů`;
}

function pluralizeContracts(count: number): string {
  if (count === 1) {
    return "1 smlouva";
  }
  if (count >= 2 && count <= 4) {
    return `${count} smlouvy`;
  }
  return `${count} smluv`;
}

/** "Klatovská 108" for one selection, "Klatovská 108 +1" for more, or
 * `allLabel` ("Všechny nemovitosti"/"Všechny stavy") for none. */
function filterTriggerLabel(selectedValues: string[], options: FilterOption[], allLabel: string): string {
  const [first, ...rest] = selectedValues;
  if (!first) {
    return allLabel;
  }
  const firstLabel = options.find((option) => option.value === first)?.label ?? first;
  return rest.length === 0 ? firstLabel : `${firstLabel} +${rest.length}`;
}

/** A multi-select filter button + popover — closes on an outside click or
 * Escape, matching a standard native `<select>`'s own dismiss behavior. */
function FilterPopover({
  triggerLabel,
  options,
  selectedValues,
  onChange,
  isOpen,
  onToggle,
  onClose,
}: {
  triggerLabel: string;
  options: FilterOption[];
  selectedValues: string[];
  onChange: (values: string[]) => void;
  isOpen: boolean;
  onToggle: () => void;
  onClose: () => void;
}) {
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    function handlePointerDown(event: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        onClose();
      }
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onClose();
      }
    }
    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen, onClose]);

  function toggleValue(value: string) {
    onChange(
      selectedValues.includes(value)
        ? selectedValues.filter((selected) => selected !== value)
        : [...selectedValues, value],
    );
  }

  return (
    <div className="relative" ref={containerRef}>
      <button
        type="button"
        aria-expanded={isOpen}
        aria-haspopup="true"
        onClick={onToggle}
        className="flex items-center gap-1.5 rounded-md border border-slate-300 bg-white px-3 py-[7px] text-sm text-slate-700 hover:bg-slate-50"
      >
        {triggerLabel}
        <svg viewBox="0 0 16 16" aria-hidden="true" className="h-3 w-3 shrink-0 fill-slate-500">
          <path d="M4 6l4 4 4-4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" fill="none" />
        </svg>
      </button>
      {isOpen ? (
        <div className="absolute z-10 mt-1 min-w-[220px] rounded-lg border border-slate-200 bg-white p-1.5 shadow-lg">
          {options.map((option) => {
            const checked = selectedValues.includes(option.value);
            return (
              <label
                key={option.value}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-slate-50"
              >
                <span
                  aria-hidden="true"
                  className={cn(
                    // pointer-events-none: this decorative visual sits
                    // directly on top of the real (sr-only) checkbox input
                    // below — without this, it silently intercepts every
                    // click meant for that input, for a mouse user and for
                    // Playwright's own actionability check alike.
                    "pointer-events-none flex h-4 w-4 shrink-0 items-center justify-center rounded border",
                    checked ? "border-brand-600 bg-brand-600" : "border-slate-300",
                  )}
                >
                  {checked ? (
                    <svg viewBox="0 0 16 16" className="h-2.5 w-2.5 fill-white">
                      <path d="M13.7 4.3a1 1 0 0 1 0 1.4l-6 6a1 1 0 0 1-1.4 0l-3-3a1 1 0 1 1 1.4-1.4L7 9.6l5.3-5.3a1 1 0 0 1 1.4 0z" />
                    </svg>
                  ) : null}
                </span>
                <input
                  type="checkbox"
                  className="sr-only"
                  checked={checked}
                  onChange={() => toggleValue(option.value)}
                />
                <span className="flex-1 text-slate-800">{option.label}</span>
                <span className="text-[13px] text-slate-400">{option.count}</span>
              </label>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

function EndingSoonBanner({ contracts, today }: { contracts: ContractSummary[]; today: string }) {
  const [first] = contracts;
  if (!first) {
    return null;
  }
  return (
    <div className="flex items-center justify-between gap-6 rounded-lg border border-amber-300 bg-amber-50 px-4 py-3">
      <div className="text-sm text-amber-900">
        {contracts.length === 1 ? (
          <p>
            {first.propertyName} · {first.unitName}: nájem končí za{" "}
            {pluralizeDays(daysUntilIsoDate(first.endsOn as string, today))} (
            {formatIsoDate(first.endsOn as string)}). Prodloužit, nebo připravit vrácení bytu?
          </p>
        ) : (
          <>
            <p className="font-medium">{pluralizeContracts(contracts.length)} končí do 30 dnů</p>
            <p className="mt-0.5 text-amber-800">
              {contracts
                .map((contract) => `${contract.propertyName} · ${contract.unitName} (${formatIsoDate(contract.endsOn as string)})`)
                .join(", ")}
            </p>
          </>
        )}
      </div>
      <Link
        to="/app/contracts/$contractId"
        params={{ contractId: first.id }}
        className="shrink-0 text-[13px] font-medium text-amber-900 hover:text-amber-950"
      >
        Otevřít
      </Link>
    </div>
  );
}

function paginationButtonClasses(disabled: boolean): string {
  return cn(
    "flex h-6 w-6 items-center justify-center rounded-md border text-sm",
    disabled ? "cursor-default border-slate-200 text-slate-300" : "border-slate-300 text-slate-700 hover:bg-slate-50",
  );
}

const LEGEND_ITEMS: { tone: keyof typeof CONTRACT_DOT_TONE_CLASSES; label: string }[] = [
  { tone: "emerald", label: "běží bez problémů" },
  { tone: "amber", label: "končí do 30 dnů" },
  { tone: "red", label: "po konci nájmu" },
  { tone: "slate", label: "zatím neběží" },
];

/** Filter and pagination state lives in the URL's `search` params (not
 * component state) — `contractsListRoute`'s own `validateSearch` in
 * `router.tsx` normalizes/defaults it — so a filtered, paginated view is
 * shareable and survives a reload. The backend's `/rental-contracts`
 * endpoint only accepts a single `filter` value; rather than extending it
 * to accept several (a real option, just not this page's choice — see
 * CLAUDE.md), this page always fetches `filter=all` and does its own
 * property/state filtering and pagination client-side, which today's real
 * data volume comfortably supports. */
export function ContractsListPage() {
  const search = useSearch({ from: "/app/contracts" });
  const navigate = useNavigate({ from: "/app/contracts" });
  const contractsQuery = useContracts("all");
  const today = todayIsoDate();
  const [openPopover, setOpenPopover] = useState<"properties" | "states" | null>(null);

  const properties = search.properties ?? [];
  const states = search.states ?? [];
  const page = search.page ?? 1;
  const pageSize = search.pageSize ?? DEFAULT_PAGE_SIZE;

  function updateSearch(patch: Partial<ContractsListSearch>) {
    void navigate({ search: (prev) => ({ ...prev, ...patch }) });
  }

  const primaryAction = (
    <Link to="/app/contracts/new" className={buttonClasses("primary")}>
      Sjednat smlouvu
    </Link>
  );

  if (contractsQuery.isPending) {
    return (
      <div className="flex flex-col gap-6">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Nájemní smlouvy</h1>
          {primaryAction}
        </div>
        <p className="text-sm text-slate-500">Načítáme smlouvy…</p>
      </div>
    );
  }

  if (contractsQuery.isError) {
    return (
      <div className="flex flex-col gap-6">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Nájemní smlouvy</h1>
          {primaryAction}
        </div>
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
      </div>
    );
  }

  const allContracts = contractsQuery.data.contracts;
  const [firstContract] = allContracts;

  if (!firstContract) {
    return (
      <div className="flex flex-col gap-6">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Nájemní smlouvy</h1>
          {primaryAction}
        </div>
        <EmptyState
          title="Zatím žádné smlouvy"
          description="Sjednejte první nájemní smlouvu k některé z vašich jednotek."
          action={
            <Link to="/app/contracts/new" className={buttonClasses("primary")}>
              Sjednat první smlouvu
            </Link>
          }
        />
      </div>
    );
  }

  const currentContracts = allContracts.filter((contract) => isCurrentlyOccupying(contract, today));
  const currentTotalMinor = currentContracts.reduce((sum, contract) => sum + contract.monthlyRentAmountMinor, 0);
  const currencyCode = (currentContracts[0] ?? firstContract).currencyCode;

  const propertyOptions = propertyFilterOptions(allContracts);
  const stateOptions = stateFilterOptions(allContracts, today);
  const filtered = filterContracts(allContracts, { properties, states }, today);
  const pageResult = paginate(filtered, page, pageSize);
  const endingSoon = contractsEndingSoon(allContracts, today);
  const hasActiveFilters = properties.length > 0 || states.length > 0;
  const rangeStart = pageResult.totalItems === 0 ? 0 : (pageResult.page - 1) * pageResult.pageSize + 1;
  const rangeEnd = Math.min(pageResult.page * pageResult.pageSize, pageResult.totalItems);

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-slate-900">Nájemní smlouvy</h1>
          <p className="text-sm text-slate-600">
            {pluralizeCurrentLeases(currentContracts.length)} · {formatMoney(currentTotalMinor, currencyCode)} měsíčně
          </p>
        </div>
        {primaryAction}
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <FilterPopover
          triggerLabel={filterTriggerLabel(properties, propertyOptions, "Všechny nemovitosti")}
          options={propertyOptions}
          selectedValues={properties}
          onChange={(values) => updateSearch({ properties: values, page: 1 })}
          isOpen={openPopover === "properties"}
          onToggle={() => setOpenPopover((current) => (current === "properties" ? null : "properties"))}
          onClose={() => setOpenPopover(null)}
        />
        <FilterPopover
          triggerLabel={filterTriggerLabel(states, stateOptions, "Všechny stavy")}
          options={stateOptions}
          selectedValues={states}
          onChange={(values) => updateSearch({ states: values as ContractStateFilter[], page: 1 })}
          isOpen={openPopover === "states"}
          onToggle={() => setOpenPopover((current) => (current === "states" ? null : "states"))}
          onClose={() => setOpenPopover(null)}
        />
        {hasActiveFilters ? (
          <button
            type="button"
            className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
            onClick={() => updateSearch({ properties: [], states: [], page: 1 })}
          >
            Zrušit filtry
          </button>
        ) : null}
        <span className="ml-auto text-[13px] text-slate-500">
          {filtered.length} z {allContracts.length} nájmů
        </span>
      </div>

      {endingSoon.length > 0 ? <EndingSoonBanner contracts={endingSoon} today={today} /> : null}

      {filtered.length === 0 ? (
        <EmptyState title="Žádné smlouvy v tomto filtru" description="Zkuste jinou nemovitost nebo stav." />
      ) : (
        <>
          {/* `Card`'s own `p-6` isn't used here on purpose: Tailwind gives
              `.p-6` and `.p-0` equal specificity, and `.p-6` happens to be
              generated later in the compiled stylesheet, so passing
              `className="p-0"` to override it does not actually win the
              cascade — the table would render with an unwanted 24px border
              of whitespace on every side. A plain `<div>` with the same
              visual classes (minus padding) sidesteps that entirely.
              `overflow-hidden` on this outer element clips the header's
              rounded corners; `overflow-x-auto` lives on the inner
              scrolling wrapper instead, so the two don't conflict. */}
          <div className="overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
            <div className="overflow-x-auto">
            <div className="min-w-[720px]">
              <div className="grid grid-cols-[1.4fr_1fr_1.1fr_130px_110px] gap-4 border-b border-slate-200 bg-slate-50 px-5 py-2.5 text-xs font-medium uppercase tracking-[0.04em] text-slate-500">
                <span>Jednotka</span>
                <span>Nájemník</span>
                <span>Doba nájmu</span>
                <span className="text-right">Nájemné</span>
                <span className="text-right">Splatnost</span>
              </div>
              {pageResult.items.map((contract) => {
                const tenantNames = contract.parties.map((party) => `${party.firstName} ${party.lastName}`).join(", ");
                const duration = contractDurationSummary(contract, today);
                const dotLabel = contractDotAriaLabel(contract, today);
                return (
                  <Link
                    key={contract.id}
                    to="/app/contracts/$contractId"
                    params={{ contractId: contract.id }}
                    className="grid grid-cols-[1.4fr_1fr_1.1fr_130px_110px] gap-4 border-b border-slate-100 px-5 py-3 text-sm hover:bg-slate-50"
                  >
                    <span className="flex items-start gap-2">
                      <span
                        role="img"
                        aria-label={dotLabel}
                        title={dotLabel}
                        className={cn("mt-[5px] h-2 w-2 shrink-0 rounded-full", CONTRACT_DOT_TONE_CLASSES[contractDotTone(contract, today)])}
                      />
                      <span>
                        <span className="block font-medium text-brand-700">{contract.unitName}</span>
                        <span className="block text-[13px] text-slate-500">{contract.propertyName}</span>
                      </span>
                    </span>
                    <span className="self-center text-slate-700">{tenantNames || "Bez nájemníka"}</span>
                    <span className="self-center">
                      <span className="block text-slate-700">{formatContractPeriod(contract.startsOn, contract.endsOn)}</span>
                      <span
                        className={cn(
                          "flex items-center gap-1.5",
                          duration.isEndingSoon ? "text-[13px] font-medium text-amber-800" : "text-[13px] text-slate-500",
                        )}
                      >
                        {duration.isEndingSoon ? (
                          <span className="h-[7px] w-[7px] shrink-0 rounded-full bg-amber-600" aria-hidden="true" />
                        ) : null}
                        {duration.text}
                      </span>
                    </span>
                    <span className="self-center text-right text-slate-900">
                      {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
                    </span>
                    <span className="self-center text-right text-slate-600">{contract.paymentDueDay}. v měsíci</span>
                  </Link>
                );
              })}
              <div className="flex items-center justify-between border-t border-slate-200 px-5 py-2">
                <div className="flex items-center gap-2 text-[13px] text-slate-500">
                  <span>Na stránku</span>
                  <select
                    value={pageSize}
                    onChange={(event) => updateSearch({ pageSize: Number(event.target.value), page: 1 })}
                    className="rounded-md border border-slate-300 bg-white px-1.5 py-0.5 text-[13px]"
                  >
                    {PAGE_SIZE_OPTIONS.map((size) => (
                      <option key={size} value={size}>
                        {size}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="flex items-center gap-3 text-[13px] text-slate-500">
                  <span>
                    {rangeStart}–{rangeEnd} z {pageResult.totalItems}
                  </span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      aria-label="Předchozí stránka"
                      disabled={pageResult.page <= 1}
                      onClick={() => updateSearch({ page: pageResult.page - 1 })}
                      className={paginationButtonClasses(pageResult.page <= 1)}
                    >
                      ‹
                    </button>
                    <button
                      type="button"
                      aria-label="Další stránka"
                      disabled={pageResult.page >= pageResult.totalPages}
                      onClick={() => updateSearch({ page: pageResult.page + 1 })}
                      className={paginationButtonClasses(pageResult.page >= pageResult.totalPages)}
                    >
                      ›
                    </button>
                  </div>
                </div>
              </div>
            </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-[18px] text-[13px] text-slate-500">
            {LEGEND_ITEMS.map((item) => (
              <span key={item.tone} className="flex items-center gap-1.5">
                <span aria-hidden="true" className={cn("h-2 w-2 rounded-full", CONTRACT_DOT_TONE_CLASSES[item.tone])} />
                {item.label}
              </span>
            ))}
            <span className="ml-auto">Kliknutím na řádek se otevře detail nájmu.</span>
          </div>
        </>
      )}
    </div>
  );
}
