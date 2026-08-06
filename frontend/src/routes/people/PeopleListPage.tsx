import { useState } from "react";

import { Link } from "@tanstack/react-router";

import type { PersonListFilter } from "@/api/people";
import { usePeople } from "@/api/usePeople";
import { Alert } from "@/components/ui/Alert";
import { buttonClasses } from "@/components/ui/buttonVariants";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { PageHeading } from "@/components/ui/PageHeading";
import { SelectInput } from "@/components/ui/SelectInput";
import { StatusBadge } from "@/components/ui/StatusBadge";
import {
  additionalCurrentUnitsPhrase,
  PERSON_STATUS_LABELS,
  PERSON_STATUS_TONES,
  personDisplayName,
} from "@/components/people/personOptions";

const FILTER_OPTIONS: { value: PersonListFilter; label: string }[] = [
  { value: "active", label: "Aktivní" },
  { value: "archived", label: "Archivované" },
  { value: "all", label: "Všechny" },
];

export function PeopleListPage() {
  const [filter, setFilter] = useState<PersonListFilter>("active");
  const peopleQuery = usePeople(filter);

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <PageHeading
          title="Nájemníci"
          description="Osoby ve vašem workspace, které se mohou stát stranou nájemní smlouvy."
        />
        <Link to="/app/people/new" className={buttonClasses("primary")}>
          Přidat osobu
        </Link>
      </div>

      <SelectInput
        label="Zobrazit"
        className="max-w-xs"
        value={filter}
        onChange={(event) => setFilter(event.target.value as PersonListFilter)}
      >
        {FILTER_OPTIONS.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </SelectInput>

      {peopleQuery.isPending ? (
        <p className="text-sm text-slate-500">Načítáme osoby…</p>
      ) : peopleQuery.isError ? (
        <Alert tone="warning" title="Osoby se nepodařilo načíst.">
          <div className="flex items-center justify-between gap-4">
            <span>Zkuste to prosím znovu.</span>
            <button
              type="button"
              className="font-medium underline"
              onClick={() => void peopleQuery.refetch()}
            >
              Zkusit znovu
            </button>
          </div>
        </Alert>
      ) : peopleQuery.data.people.length === 0 ? (
        <EmptyState
          title="Zatím žádné osoby"
          description="Přidejte první osobu, kterou později přiřadíte k nájemní smlouvě."
          action={
            <Link to="/app/people/new" className={buttonClasses("primary")}>
              Přidat první osobu
            </Link>
          }
        />
      ) : (
        <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {peopleQuery.data.people.map((person) => (
            <li key={person.id}>
              <Link
                to="/app/people/$personId"
                params={{ personId: person.id }}
                className="block focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
              >
                <Card className="flex h-full flex-col gap-2 transition-shadow hover:shadow-md">
                  <div className="flex items-start justify-between gap-2">
                    <p className="font-semibold text-slate-900">{personDisplayName(person)}</p>
                    {person.status !== "active" ? (
                      <StatusBadge tone={PERSON_STATUS_TONES[person.status]}>
                        {PERSON_STATUS_LABELS[person.status]}
                      </StatusBadge>
                    ) : null}
                  </div>
                  {person.email || person.phone ? (
                    <p className="text-sm text-slate-600">
                      {[person.email, person.phone].filter(Boolean).join(" · ")}
                    </p>
                  ) : null}
                  <p className="mt-auto text-sm text-slate-500">
                    {person.currentUnitName
                      ? `${person.currentPropertyName} · ${person.currentUnitName}`
                      : "Zatím bez aktuální smlouvy"}
                    {person.additionalCurrentUnitsCount > 0
                      ? ` (${additionalCurrentUnitsPhrase(person.additionalCurrentUnitsCount)})`
                      : null}
                  </p>
                </Card>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
