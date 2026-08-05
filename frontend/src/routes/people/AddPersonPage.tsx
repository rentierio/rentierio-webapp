import { useState } from "react";

import { useNavigate } from "@tanstack/react-router";

import { ApiRequestError } from "@/api/http";
import { useCreatePerson } from "@/api/useCreatePerson";
import { PageHeading } from "@/components/ui/PageHeading";
import { PersonForm } from "@/components/people/PersonForm";
import { BLANK_PERSON_DRAFT, toPersonInput } from "@/components/people/personModel";
import type { PersonDraft } from "@/components/people/personModel";

export function AddPersonPage() {
  const navigate = useNavigate();
  const createPerson = useCreatePerson();
  const [submitError, setSubmitError] = useState<string | null>(null);

  async function handleSubmit(values: PersonDraft) {
    setSubmitError(null);
    try {
      const created = await createPerson.mutateAsync(toPersonInput(values));
      void navigate({ to: "/app/people/$personId", params: { personId: created.id } });
    } catch (error) {
      setSubmitError(
        error instanceof ApiRequestError && error.code === "validation_failed"
          ? "Zkontrolujte prosím zadané údaje."
          : "Osobu se nepodařilo uložit.",
      );
    }
  }

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6">
      <PageHeading title="Přidat osobu" description="Založte novou osobu ve vašem workspace." />
      <PersonForm
        defaultValues={BLANK_PERSON_DRAFT}
        onSubmit={(values) => void handleSubmit(values)}
        isSubmitting={createPerson.isPending}
        submitLabel="Přidat osobu"
        submittingLabel="Ukládáme…"
        submitError={submitError}
        onCancel={() => void navigate({ to: "/app/people" })}
      />
    </div>
  );
}
