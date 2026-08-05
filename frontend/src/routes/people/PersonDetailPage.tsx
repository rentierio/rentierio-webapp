import { useState } from "react";

import { Link, useParams } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/http";
import { useArchivePerson } from "@/api/useArchivePerson";
import { usePersonDetail } from "@/api/usePersonDetail";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  formatContractPeriod,
  TEMPORAL_STATE_LABELS,
  TEMPORAL_STATE_TONES,
} from "@/components/contracts/contractOptions";
import { PERSON_STATUS_LABELS, PERSON_STATUS_TONES, personDisplayName } from "@/components/people/personOptions";
import { formatIsoDate } from "@/lib/date";
import { formatMoney } from "@/lib/money";

export function PersonDetailPage() {
  const { personId } = useParams({ from: "/app/people/$personId" });
  const personQuery = usePersonDetail(personId);
  const archivePerson = useArchivePerson();

  const [showArchiveConfirm, setShowArchiveConfirm] = useState(false);
  const [archiveError, setArchiveError] = useState<string | null>(null);

  if (personQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme osobu…</p>;
  }

  if (personQuery.isError) {
    const notFound = personQuery.error.code === "person_not_found";
    return (
      <Alert tone="warning" title={notFound ? "Tato osoba nebyla nalezena." : "Osobu se nepodařilo načíst."}>
        <div className="flex items-center justify-between gap-4">
          <Link to="/app/people" className="font-medium underline">
            Zpět na seznam osob
          </Link>
          {notFound ? null : (
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void personQuery.refetch()}
            >
              Zkusit znovu
            </button>
          )}
        </div>
      </Alert>
    );
  }

  const person = personQuery.data;
  const isActive = person.status === "active";

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading title={personDisplayName(person)} />
        <div className="flex items-center gap-3">
          <StatusBadge tone={PERSON_STATUS_TONES[person.status]}>
            {PERSON_STATUS_LABELS[person.status]}
          </StatusBadge>
          {isActive ? (
            <>
              <Link
                to="/app/people/$personId/edit"
                params={{ personId }}
                className={buttonClasses("secondary")}
                aria-label={`Upravit osobu ${personDisplayName(person)}`}
              >
                Upravit
              </Link>
              <button
                type="button"
                className={buttonClasses("secondary")}
                aria-label={`Archivovat osobu ${personDisplayName(person)}`}
                onClick={() => setShowArchiveConfirm(true)}
              >
                Archivovat
              </button>
            </>
          ) : null}
        </div>
      </div>

      <Card className="grid gap-4 sm:grid-cols-2">
        <div>
          <p className="text-sm text-slate-500">E-mail</p>
          <p className="text-sm text-slate-900">{person.email ?? "—"}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Telefon</p>
          <p className="text-sm text-slate-900">{person.phone ?? "—"}</p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Datum narození</p>
          <p className="text-sm text-slate-900">
            {person.dateOfBirth ? formatIsoDate(person.dateOfBirth) : "—"}
          </p>
        </div>
        <div>
          <p className="text-sm text-slate-500">Adresa</p>
          <p className="text-sm text-slate-900">
            {person.address
              ? [
                  `${person.address.street} ${person.address.houseNumber}`.trim(),
                  person.address.addressLine2,
                  `${person.address.postalCode} ${person.address.city}`.trim(),
                ]
                  .filter(Boolean)
                  .join(", ")
              : "—"}
          </p>
        </div>
        {person.note ? (
          <div className="sm:col-span-2">
            <p className="text-sm text-slate-500">Poznámka</p>
            <p className="text-sm text-slate-900">{person.note}</p>
          </div>
        ) : null}
      </Card>

      <div>
        <h2 className="text-lg font-semibold text-slate-900">Nájemní smlouvy</h2>
      </div>

      {person.contracts.length === 0 ? (
        <EmptyState
          title="Zatím žádné smlouvy"
          description="Tato osoba zatím není stranou žádné nájemní smlouvy."
        />
      ) : (
        <ul className="flex flex-col gap-3">
          {person.contracts.map((contract) => (
            <li key={contract.id}>
              <Link
                to="/app/contracts/$contractId"
                params={{ contractId: contract.id }}
                className="block focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
              >
                <Card className="flex flex-wrap items-center justify-between gap-3 transition-shadow hover:shadow-md">
                  <div>
                    <p className="font-medium text-slate-900">
                      {contract.propertyName} · {contract.unitName}
                    </p>
                    <p className="text-sm text-slate-500">
                      {formatContractPeriod(contract.startsOn, contract.endsOn)} ·{" "}
                      {formatMoney(contract.monthlyRentAmountMinor, contract.currencyCode)}/měsíc
                    </p>
                  </div>
                  <StatusBadge tone={TEMPORAL_STATE_TONES[contract.temporalState]}>
                    {TEMPORAL_STATE_LABELS[contract.temporalState]}
                  </StatusBadge>
                </Card>
              </Link>
            </li>
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={showArchiveConfirm}
        title="Archivovat osobu?"
        confirmLabel="Archivovat"
        confirmingLabel="Archivujeme…"
        isConfirming={archivePerson.isPending}
        errorMessage={archiveError}
        onCancel={() => {
          setShowArchiveConfirm(false);
          setArchiveError(null);
        }}
        onConfirm={() => {
          setArchiveError(null);
          archivePerson.mutate(personId, {
            onSuccess: () => setShowArchiveConfirm(false),
            onError: (error) => {
              setArchiveError(
                error instanceof ApiRequestError &&
                  error.code === "person_has_current_or_future_contract"
                  ? "Osobu nelze archivovat, dokud má aktuální nebo budoucí nájemní smlouvu."
                  : "Osobu se nepodařilo archivovat.",
              );
            },
          });
        }}
      >
        Osoba zmizí z aktivního seznamu a z výběru nájemníků pro nové smlouvy. Historie jejích
        smluv zůstane beze změny — nic se fyzicky nemaže.
      </ConfirmDialog>
    </div>
  );
}
