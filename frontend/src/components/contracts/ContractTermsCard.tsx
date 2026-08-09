import { useEffect, useRef, useState } from "react";
import { Link } from "@tanstack/react-router";

import type {
  ContractSummary,
  PendingEndsOnChange,
  PendingMonthlyRentAmountChange,
  PendingPaymentDueDayChange,
  ProposeEndsOnChangeInput,
  ProposeMonthlyRentAmountChangeInput,
  ProposePaymentDueDayChangeInput,
} from "@/api/rentalContracts";
import { ApiRequestError } from "@/api/http";
import { useCancelPendingEndsOnChange, useProposeEndsOnChange } from "@/api/useEndsOnChange";
import {
  useCancelPendingMonthlyRentAmountChange,
  useProposeMonthlyRentAmountChange,
} from "@/api/useMonthlyRentAmountChange";
import {
  useCancelPendingPaymentDueDayChange,
  useProposePaymentDueDayChange,
} from "@/api/usePaymentDueDayChange";
import { CONTRACT_STATUS_LABELS, formatContractPeriod } from "@/components/contracts/contractOptions";
import { ProposeEndsOnChangeDialog } from "@/components/contracts/ProposeEndsOnChangeDialog";
import { ProposeMonthlyRentAmountChangeDialog } from "@/components/contracts/ProposeMonthlyRentAmountChangeDialog";
import { ProposePaymentDueDayChangeDialog } from "@/components/contracts/ProposePaymentDueDayChangeDialog";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

function describePendingChangeError(error: unknown, fallback: string): string {
  if (!(error instanceof ApiRequestError)) {
    return fallback;
  }
  if (error.code === "invalid_contract_transition") {
    return "Tuto smlouvu již nelze upravit — její stav se mezitím změnil.";
  }
  return fallback;
}

const PENDING_FIELD_ERROR_MESSAGES: Record<string, Record<string, string>> = {
  endsOn: {
    before_start: "Datum nesmí předcházet datu zahájení nájmu.",
    unchanged: "Nové datum se musí lišit od stávajícího konce nájmu.",
  },
  paymentDueDay: {
    out_of_range: "Den splatnosti musí být mezi 1 a 31.",
    unchanged: "Nový den splatnosti se musí lišit od stávajícího.",
  },
  monthlyRentAmountMinor: {
    out_of_range: "Zadejte kladnou částku nájemného v rozumné výši.",
    unchanged: "Nové nájemné se musí lišit od stávajícího.",
  },
};

function extractPendingFieldErrors(error: unknown): Record<string, string> | null {
  if (!(error instanceof ApiRequestError) || error.code !== "validation_failed" || !error.fields) {
    return null;
  }
  const mapped: Record<string, string> = {};
  for (const field of error.fields) {
    const message = PENDING_FIELD_ERROR_MESSAGES[field.field]?.[field.code];
    if (message) {
      mapped[field.field] = message;
    }
  }
  return mapped;
}

/** `Návrh {value} · {kind}` — the amber-free inline preview a proposed
 * change renders as, directly under the condition it targets. `Upravit`/
 * `Zrušit` act on this specific proposal, not on the card as a whole —
 * `fieldLabel` (e.g. "doby nájmu", matching the propose/confirm dialogs'
 * own title wording) only drives each button's `aria-label`, so multiple
 * simultaneous proposals stay independently targetable for assistive tech
 * and tests without changing either button's visible text. */
function PendingChangeRow({
  valueText,
  kindText,
  fieldLabel,
  onEdit,
  onRequestCancelChange,
}: {
  valueText: string;
  kindText: string;
  fieldLabel: string;
  onEdit: () => void;
  onRequestCancelChange: () => void;
}) {
  return (
    <div className="flex items-baseline justify-between gap-3 border-l-2 border-brand-600 py-0.5 pl-2.5">
      <p className="text-[13px] text-slate-700">
        <span className="font-semibold text-brand-700">Návrh</span> {valueText} · {kindText}
      </p>
      <div className="flex gap-3">
        <button
          type="button"
          className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
          aria-label={`Upravit navrženou změnu ${fieldLabel}`}
          onClick={onEdit}
        >
          Upravit
        </button>
        <button
          type="button"
          className="text-[13px] font-medium text-red-600 hover:text-red-700"
          aria-label={`Zrušit navrženou změnu ${fieldLabel}`}
          onClick={onRequestCancelChange}
        >
          Zrušit
        </button>
      </div>
    </div>
  );
}

interface ProposeChangeMenuItem {
  key: string;
  label: string;
  onSelect: () => void;
}

/** The card header's single "Navrhnout změnu" entry point — up to three
 * conditions (doba nájmu/nájemné/den splatnosti) can independently need a
 * proposal, but the header only ever shows one link. With exactly one
 * still-open condition, clicking it opens that condition's own dialog
 * directly; with more than one, it opens a small picker listing just the
 * still-open ones, mirroring `ContractsListPage.tsx`'s own filter-dropdown
 * pattern (click-outside/Escape to close). Nothing renders once every
 * proposable condition already has a live proposal. */
function ProposeChangeMenu({ items }: { items: ProposeChangeMenuItem[] }) {
  const [isOpen, setIsOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    function handlePointerDown(event: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setIsOpen(false);
      }
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setIsOpen(false);
      }
    }
    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [isOpen]);

  if (items.length === 0) {
    return null;
  }

  const hasChoice = items.length > 1;

  return (
    <div className="relative" ref={containerRef}>
      <button
        type="button"
        className="text-[13px] font-medium text-brand-600 hover:text-brand-700"
        aria-haspopup={hasChoice ? "true" : undefined}
        aria-expanded={hasChoice ? isOpen : undefined}
        onClick={() => {
          if (hasChoice) {
            setIsOpen((open) => !open);
          } else {
            items[0]?.onSelect();
          }
        }}
      >
        Navrhnout změnu
      </button>
      {isOpen && hasChoice ? (
        <div className="absolute right-0 z-10 mt-1 min-w-[180px] rounded-lg border border-slate-200 bg-white p-1.5 shadow-lg">
          {items.map((item) => (
            <button
              key={item.key}
              type="button"
              className="block w-full rounded-md px-2.5 py-1.5 text-left text-sm text-slate-700 hover:bg-slate-50"
              onClick={() => {
                setIsOpen(false);
                item.onSelect();
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}

function describeEndsOnProposal(currentEndsOn: string | null, pending: PendingEndsOnChange) {
  const valueText = pending.endsOn ? `do ${formatIsoDate(pending.endsOn)}` : "na dobu neurčitou";
  let kindText: string;
  if (pending.endsOn === null) {
    kindText = "změna na dobu neurčitou";
  } else if (currentEndsOn === null) {
    kindText = "změna doby nájmu";
  } else if (pending.endsOn > currentEndsOn) {
    kindText = "prodloužení nájmu";
  } else {
    kindText = "zkrácení nájmu";
  }
  return { valueText, kindText };
}

function describeRentProposal(
  currentMonthlyRentAmountMinor: number,
  pending: PendingMonthlyRentAmountChange,
  currencyCode: string,
) {
  return {
    valueText: formatMoney(pending.monthlyRentAmountMinor, currencyCode),
    kindText:
      pending.monthlyRentAmountMinor > currentMonthlyRentAmountMinor
        ? "navýšení nájemného"
        : "snížení nájemného",
  };
}

function describeDueDayProposal(pending: PendingPaymentDueDayChange) {
  return {
    valueText: `${pending.paymentDueDay}. den v měsíci`,
    kindText: "změna dne splatnosti",
  };
}

/** Czech "1 navržená změna"/"2 navržené změny"/"5 navržených změn"
 * agreement — mirrors `contractOptions.ts`'s `pluralizeDays`, kept local
 * since it's only ever used by this card's own footer. */
function pluralizeChanges(count: number): string {
  if (count === 1) {
    return "1 navržená změna";
  }
  if (count >= 2 && count <= 4) {
    return `${count} navržené změny`;
  }
  return `${count} navržených změn`;
}

/** The footer's own summary line, derived entirely from the contract's
 * live proposals — never hardcoded. `earliestProposedAt` is an ISO
 * datetime; only its date portion is shown. */
function describePendingChangesSummary(pendingCount: number, earliestProposedAt: string): string {
  const pronoun = pendingCount === 1 ? "ji" : "je";
  return `${pluralizeChanges(pendingCount)} · účinnost od ${formatIsoDate(
    earliestProposedAt.slice(0, 10),
  )}. Schválí ${pronoun} až podepsaný dodatek.`;
}

/** The Přehled tab's "Podmínky smlouvy" card — the design's fixed six
 * fields, plus two conditional ones (skutečné ukončení, poznámka) this
 * codebase already tracked before the redesign and that would otherwise be
 * lost by following the design's field list literally.
 *
 * Once a contract is signed (`status === "confirmed"`), its own
 * `monthlyRentAmountMinor`/`endsOn`/`paymentDueDay` can no longer be
 * edited directly — see CLAUDE.md's "People and rental contracts" section
 * — so a landlord instead *proposes* a pending change to any of the three
 * fields. Each proposal renders inline under the exact condition it
 * targets (`PendingChangeRow`) rather than as a card-wide banner, so it
 * reads as "this specific term has a pending change" and not "something
 * changed about the card." The current value is never struck through —
 * it's still the one in force. `Navrhnout změnu` for a field that has no
 * pending change lives in the card header (one link per proposable field
 * still open, not one link per field's own row) so it never gets visually
 * mistaken for belonging to whichever field happens to render last. The
 * footer only appears with at least one live proposal, and only ever
 * links out to Dokumenty for the actual amendment — this card itself has
 * no "Vytvořit dodatek" action.
 *
 * The rent proposal here is deliberately independent of the contract's
 * own `rent`-category recurring charge on the Poplatky tab, which remains
 * the sole mechanism actually pricing what's billed. */
export function ContractTermsCard({ contract }: { contract: ContractSummary }) {
  const proposeEndsOnChange = useProposeEndsOnChange(contract.id);
  const cancelPendingEndsOnChange = useCancelPendingEndsOnChange(contract.id);
  const proposePaymentDueDayChange = useProposePaymentDueDayChange(contract.id);
  const cancelPendingPaymentDueDayChange = useCancelPendingPaymentDueDayChange(contract.id);
  const proposeMonthlyRentAmountChange = useProposeMonthlyRentAmountChange(contract.id);
  const cancelPendingMonthlyRentAmountChange = useCancelPendingMonthlyRentAmountChange(
    contract.id,
  );

  const [endsOnDialogOpen, setEndsOnDialogOpen] = useState(false);
  const [endsOnError, setEndsOnError] = useState<string | null>(null);
  const [endsOnFieldErrors, setEndsOnFieldErrors] = useState<Record<string, string> | null>(null);
  const [cancelEndsOnOpen, setCancelEndsOnOpen] = useState(false);
  const [cancelEndsOnError, setCancelEndsOnError] = useState<string | null>(null);

  const [dueDayDialogOpen, setDueDayDialogOpen] = useState(false);
  const [dueDayError, setDueDayError] = useState<string | null>(null);
  const [dueDayFieldErrors, setDueDayFieldErrors] = useState<Record<string, string> | null>(null);
  const [cancelDueDayOpen, setCancelDueDayOpen] = useState(false);
  const [cancelDueDayError, setCancelDueDayError] = useState<string | null>(null);

  const [rentDialogOpen, setRentDialogOpen] = useState(false);
  const [rentError, setRentError] = useState<string | null>(null);
  const [rentFieldErrors, setRentFieldErrors] = useState<Record<string, string> | null>(null);
  const [cancelRentOpen, setCancelRentOpen] = useState(false);
  const [cancelRentError, setCancelRentError] = useState<string | null>(null);

  const canProposeChanges = contract.status === "confirmed";

  function submitEndsOnChange(input: ProposeEndsOnChangeInput) {
    setEndsOnError(null);
    setEndsOnFieldErrors(null);
    proposeEndsOnChange.mutate(input, {
      onSuccess: () => setEndsOnDialogOpen(false),
      onError: (error) => {
        setEndsOnError(describePendingChangeError(error, "Změnu se nepodařilo navrhnout."));
        setEndsOnFieldErrors(extractPendingFieldErrors(error));
      },
    });
  }

  function submitPaymentDueDayChange(input: ProposePaymentDueDayChangeInput) {
    setDueDayError(null);
    setDueDayFieldErrors(null);
    proposePaymentDueDayChange.mutate(input, {
      onSuccess: () => setDueDayDialogOpen(false),
      onError: (error) => {
        setDueDayError(describePendingChangeError(error, "Změnu se nepodařilo navrhnout."));
        setDueDayFieldErrors(extractPendingFieldErrors(error));
      },
    });
  }

  function submitMonthlyRentAmountChange(input: ProposeMonthlyRentAmountChangeInput) {
    setRentError(null);
    setRentFieldErrors(null);
    proposeMonthlyRentAmountChange.mutate(input, {
      onSuccess: () => setRentDialogOpen(false),
      onError: (error) => {
        setRentError(describePendingChangeError(error, "Změnu se nepodařilo navrhnout."));
        setRentFieldErrors(extractPendingFieldErrors(error));
      },
    });
  }

  const pendingProposedAtDates = [
    contract.pendingEndsOnChange?.proposedAt,
    contract.pendingMonthlyRentAmountChange?.proposedAt,
    contract.pendingPaymentDueDayChange?.proposedAt,
  ].filter((proposedAt): proposedAt is string => proposedAt != null);
  const pendingCount = pendingProposedAtDates.length;
  // ISO 8601 datetimes sort correctly as plain strings.
  const earliestProposedAt =
    pendingCount > 0 ? pendingProposedAtDates.reduce((a, b) => (a < b ? a : b)) : null;

  return (
    <div className="flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white shadow-sm">
      <div className="flex items-center justify-between border-b border-slate-200 px-6 py-4">
        <h2 className="text-[15px] font-semibold text-slate-900">Podmínky smlouvy</h2>
        {canProposeChanges ? (
          <ProposeChangeMenu
            items={[
              !contract.pendingEndsOnChange
                ? {
                    key: "endsOn",
                    label: "Doba nájmu",
                    onSelect: () => {
                      setEndsOnError(null);
                      setEndsOnFieldErrors(null);
                      setEndsOnDialogOpen(true);
                    },
                  }
                : null,
              !contract.pendingMonthlyRentAmountChange
                ? {
                    key: "rent",
                    label: "Nájemné",
                    onSelect: () => {
                      setRentError(null);
                      setRentFieldErrors(null);
                      setRentDialogOpen(true);
                    },
                  }
                : null,
              !contract.pendingPaymentDueDayChange
                ? {
                    key: "dueDay",
                    label: "Den splatnosti",
                    onSelect: () => {
                      setDueDayError(null);
                      setDueDayFieldErrors(null);
                      setDueDayDialogOpen(true);
                    },
                  }
                : null,
            ].filter((item): item is ProposeChangeMenuItem => item !== null)}
          />
        ) : null}
      </div>

      <div className="grid grid-cols-1 gap-5 gap-x-8 px-6 py-5 md:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Stav smlouvy</p>
            <p className="text-sm text-slate-900">{CONTRACT_STATUS_LABELS[contract.status]}</p>
          </div>
        </div>

        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Doba nájmu</p>
            <p className="text-sm text-slate-900">
              {formatContractPeriod(contract.startsOn, contract.endsOn)}
            </p>
          </div>
          {contract.pendingEndsOnChange ? (
            <PendingChangeRow
              {...describeEndsOnProposal(contract.endsOn, contract.pendingEndsOnChange)}
              fieldLabel="doby nájmu"
              onEdit={() => {
                setEndsOnError(null);
                setEndsOnFieldErrors(null);
                setEndsOnDialogOpen(true);
              }}
              onRequestCancelChange={() => {
                setCancelEndsOnError(null);
                setCancelEndsOnOpen(true);
              }}
            />
          ) : null}
        </div>

        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Smluvní měsíční nájemné</p>
            <p className="text-sm text-slate-900">
              {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}
            </p>
          </div>
          {contract.pendingMonthlyRentAmountChange ? (
            <PendingChangeRow
              {...describeRentProposal(
                contract.monthlyRentAmountMinor,
                contract.pendingMonthlyRentAmountChange,
                contract.currencyCode,
              )}
              fieldLabel="nájemného"
              onEdit={() => {
                setRentError(null);
                setRentFieldErrors(null);
                setRentDialogOpen(true);
              }}
              onRequestCancelChange={() => {
                setCancelRentError(null);
                setCancelRentOpen(true);
              }}
            />
          ) : null}
        </div>

        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Vratná kauce (požadováno)</p>
            <p className="text-sm text-slate-900">
              {formatMoney(contract.requiredDepositAmountMinor, contract.currencyCode)}
            </p>
          </div>
        </div>

        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Den splatnosti</p>
            <p className="text-sm text-slate-900">{contract.paymentDueDay}. den v měsíci</p>
          </div>
          {contract.pendingPaymentDueDayChange ? (
            <PendingChangeRow
              {...describeDueDayProposal(contract.pendingPaymentDueDayChange)}
              fieldLabel="dne splatnosti"
              onEdit={() => {
                setDueDayError(null);
                setDueDayFieldErrors(null);
                setDueDayDialogOpen(true);
              }}
              onRequestCancelChange={() => {
                setCancelDueDayError(null);
                setCancelDueDayOpen(true);
              }}
            />
          ) : null}
        </div>

        <div className="flex flex-col gap-1.5">
          <div>
            <p className="text-[13px] text-slate-500">Číslo smlouvy</p>
            <p className="text-sm text-slate-900">{contract.contractNumber ?? "—"}</p>
          </div>
        </div>

        {contract.terminatedOn ? (
          <div className="flex flex-col gap-1.5">
            <div>
              <p className="text-[13px] text-slate-500">Skutečné ukončení</p>
              <p className="text-sm text-slate-900">{formatIsoDate(contract.terminatedOn)}</p>
            </div>
          </div>
        ) : null}
        {contract.note ? (
          <div className="flex flex-col gap-1.5 md:col-span-2">
            <div>
              <p className="text-[13px] text-slate-500">Poznámka</p>
              <p className="text-sm text-slate-900">{contract.note}</p>
            </div>
          </div>
        ) : null}
      </div>

      {pendingCount > 0 && earliestProposedAt ? (
        <div className="flex flex-wrap items-center justify-between gap-4 border-t border-slate-200 bg-slate-50 px-6 py-[11px] text-[13px] text-slate-500 md:flex-nowrap">
          <p>{describePendingChangesSummary(pendingCount, earliestProposedAt)}</p>
          <Link
            to="/app/contracts/$contractId/dokumenty"
            params={{ contractId: contract.id }}
            className="whitespace-nowrap font-medium text-brand-600 hover:text-brand-700"
          >
            Vytvořit dodatek v Dokumentech
          </Link>
        </div>
      ) : null}

      {endsOnDialogOpen ? (
        <ProposeEndsOnChangeDialog
          contractStartsOn={contract.startsOn}
          currentEndsOn={contract.endsOn}
          existingPending={contract.pendingEndsOnChange}
          isSubmitting={proposeEndsOnChange.isPending}
          submitError={endsOnError}
          fieldErrors={endsOnFieldErrors}
          onCancel={() => setEndsOnDialogOpen(false)}
          onSubmit={submitEndsOnChange}
          onRequestCancelChange={
            contract.pendingEndsOnChange
              ? () => {
                  setEndsOnDialogOpen(false);
                  setCancelEndsOnError(null);
                  setCancelEndsOnOpen(true);
                }
              : null
          }
        />
      ) : null}

      {cancelEndsOnOpen ? (
        <ConfirmDialog
          open={cancelEndsOnOpen}
          title="Zrušit navrženou změnu doby nájmu?"
          confirmLabel="Zrušit návrh"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={cancelPendingEndsOnChange.isPending}
          errorMessage={cancelEndsOnError}
          onCancel={() => setCancelEndsOnOpen(false)}
          onConfirm={() => {
            setCancelEndsOnError(null);
            cancelPendingEndsOnChange.mutate(undefined, {
              onSuccess: () => setCancelEndsOnOpen(false),
              onError: (error) =>
                setCancelEndsOnError(describePendingChangeError(error, "Návrh se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit navrženou změnu doby nájmu?
        </ConfirmDialog>
      ) : null}

      {dueDayDialogOpen ? (
        <ProposePaymentDueDayChangeDialog
          currentPaymentDueDay={contract.paymentDueDay}
          existingPending={contract.pendingPaymentDueDayChange}
          isSubmitting={proposePaymentDueDayChange.isPending}
          submitError={dueDayError}
          fieldErrors={dueDayFieldErrors}
          onCancel={() => setDueDayDialogOpen(false)}
          onSubmit={submitPaymentDueDayChange}
          onRequestCancelChange={
            contract.pendingPaymentDueDayChange
              ? () => {
                  setDueDayDialogOpen(false);
                  setCancelDueDayError(null);
                  setCancelDueDayOpen(true);
                }
              : null
          }
        />
      ) : null}

      {cancelDueDayOpen ? (
        <ConfirmDialog
          open={cancelDueDayOpen}
          title="Zrušit navrženou změnu dne splatnosti?"
          confirmLabel="Zrušit návrh"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={cancelPendingPaymentDueDayChange.isPending}
          errorMessage={cancelDueDayError}
          onCancel={() => setCancelDueDayOpen(false)}
          onConfirm={() => {
            setCancelDueDayError(null);
            cancelPendingPaymentDueDayChange.mutate(undefined, {
              onSuccess: () => setCancelDueDayOpen(false),
              onError: (error) =>
                setCancelDueDayError(describePendingChangeError(error, "Návrh se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit navrženou změnu dne splatnosti?
        </ConfirmDialog>
      ) : null}

      {rentDialogOpen ? (
        <ProposeMonthlyRentAmountChangeDialog
          currentMonthlyRentAmountMinor={contract.monthlyRentAmountMinor}
          currencyCode={contract.currencyCode}
          existingPending={contract.pendingMonthlyRentAmountChange}
          isSubmitting={proposeMonthlyRentAmountChange.isPending}
          submitError={rentError}
          fieldErrors={rentFieldErrors}
          onCancel={() => setRentDialogOpen(false)}
          onSubmit={submitMonthlyRentAmountChange}
          onRequestCancelChange={
            contract.pendingMonthlyRentAmountChange
              ? () => {
                  setRentDialogOpen(false);
                  setCancelRentError(null);
                  setCancelRentOpen(true);
                }
              : null
          }
        />
      ) : null}

      {cancelRentOpen ? (
        <ConfirmDialog
          open={cancelRentOpen}
          title="Zrušit navrženou změnu nájemného?"
          confirmLabel="Zrušit návrh"
          confirmingLabel="Rušíme…"
          cancelLabel="Zavřít"
          isConfirming={cancelPendingMonthlyRentAmountChange.isPending}
          errorMessage={cancelRentError}
          onCancel={() => setCancelRentOpen(false)}
          onConfirm={() => {
            setCancelRentError(null);
            cancelPendingMonthlyRentAmountChange.mutate(undefined, {
              onSuccess: () => setCancelRentOpen(false),
              onError: (error) =>
                setCancelRentError(describePendingChangeError(error, "Návrh se nepodařilo zrušit.")),
            });
          }}
        >
          Opravdu zrušit navrženou změnu nájemného?
        </ConfirmDialog>
      ) : null}
    </div>
  );
}
