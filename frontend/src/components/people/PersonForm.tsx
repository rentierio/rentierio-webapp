import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";

import { Alert } from "@/components/ui/Alert";
import { Button } from "@/components/ui/Button";
import { PersonFields } from "@/components/people/PersonFields";
import type { PersonDraft } from "@/components/people/personModel";
import { personDraftSchema } from "@/components/people/personSchemas";

/** A single person's form, shared by the add-person and edit-person pages —
 * mirrors `UnitForm.tsx`'s shape. The contract wizard's inline "new tenant"
 * step has its own array-based form instead, since it edits several people
 * (and their primary-contact flag) at once. */
export function PersonForm({
  defaultValues,
  onSubmit,
  isSubmitting,
  submitLabel,
  submittingLabel,
  submitError,
  onCancel,
}: {
  defaultValues: PersonDraft;
  onSubmit: (values: PersonDraft) => void;
  isSubmitting: boolean;
  submitLabel: string;
  submittingLabel: string;
  submitError: string | null;
  onCancel: () => void;
}) {
  const {
    register,
    handleSubmit,
    formState: { errors },
  } = useForm<PersonDraft>({
    resolver: zodResolver(personDraftSchema),
    defaultValues,
  });

  return (
    <form
      onSubmit={(event) => void handleSubmit(onSubmit)(event)}
      noValidate
      className="flex flex-col gap-6"
    >
      {submitError ? <Alert tone="warning">{submitError}</Alert> : null}

      <fieldset className="flex flex-col gap-6">
        <legend className="sr-only">Údaje osoby</legend>
        <PersonFields
          bind={(field) => register(field)}
          fieldError={(field) => errors[field]?.message}
        />
      </fieldset>

      <div className="flex justify-between gap-3">
        <Button type="button" variant="secondary" onClick={onCancel} disabled={isSubmitting}>
          Zrušit
        </Button>
        <Button type="submit" disabled={isSubmitting}>
          {isSubmitting ? submittingLabel : submitLabel}
        </Button>
      </div>
    </form>
  );
}
