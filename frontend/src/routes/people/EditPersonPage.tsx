import { useState } from "react";

import { Link, useNavigate, useParams } from "@tanstack/react-router";

import type { PersonDetail } from "@/api/people";
import { ApiRequestError } from "@/api/http";
import { usePersonDetail } from "@/api/usePersonDetail";
import { useUpdatePerson } from "@/api/useUpdatePerson";
import { Alert } from "@/components/ui/Alert";
import { PageHeading } from "@/components/ui/PageHeading";
import { PersonForm } from "@/components/people/PersonForm";
import { toPersonDraft, toPersonInput } from "@/components/people/personModel";
import { personDisplayName } from "@/components/people/personOptions";
import type { PersonDraft } from "@/components/people/personModel";

export function EditPersonPage() {
  const { personId } = useParams({ from: "/app/people/$personId/edit" });
  const personQuery = usePersonDetail(personId);

  if (personQuery.isPending) {
    return <p className="text-sm text-slate-500">Načítáme osobu…</p>;
  }

  if (personQuery.isError) {
    return (
      <Alert tone="warning" title="Tato osoba nebyla nalezena.">
        <Link to="/app/people" className="font-medium underline">
          Zpět na seznam osob
        </Link>
      </Alert>
    );
  }

  if (personQuery.data.status !== "active") {
    return (
      <Alert tone="warning" title="Archivovanou osobu nelze upravovat.">
        <Link
          to="/app/people/$personId"
          params={{ personId }}
          className="font-medium underline"
        >
          Zpět na detail osoby
        </Link>
      </Alert>
    );
  }

  return <EditPersonForm person={personQuery.data} />;
}

function EditPersonForm({ person }: { person: PersonDetail }) {
  const navigate = useNavigate();
  const updatePerson = useUpdatePerson(person.id);
  const [submitError, setSubmitError] = useState<string | null>(null);

  async function handleSubmit(values: PersonDraft) {
    setSubmitError(null);
    try {
      await updatePerson.mutateAsync(toPersonInput(values));
      void navigate({ to: "/app/people/$personId", params: { personId: person.id } });
    } catch (error) {
      setSubmitError(
        error instanceof ApiRequestError && error.code === "validation_failed"
          ? "Zkontrolujte prosím zadané údaje."
          : "Změny se nepodařilo uložit.",
      );
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <PageHeading title="Upravit osobu" description={personDisplayName(person)} />
      <PersonForm
        defaultValues={toPersonDraft(person)}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={updatePerson.isPending}
        submitLabel="Uložit změny"
        submittingLabel="Ukládáme…"
        submitError={submitError}
        onCancel={() =>
          void navigate({ to: "/app/people/$personId", params: { personId: person.id } })
        }
      />
    </div>
  );
}
