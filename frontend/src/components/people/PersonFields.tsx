import type { UseFormRegisterReturn } from "react-hook-form";

import { TextareaInput } from "@/components/ui/TextareaInput";
import { TextInput } from "@/components/ui/TextInput";
import type { PersonDraft } from "@/components/people/personModel";

/**
 * The person field set (name, contact, date of birth, address, note),
 * shared by the standalone person add/edit pages (`PersonForm.tsx`) and the
 * contract wizard's inline "new tenant" step — mirrors `UnitFields.tsx`'s
 * `bind`/`fieldError` binder-function shape so it stays agnostic to
 * whether the caller's react-hook-form instance is keyed on a single
 * `PersonDraft` or on an array element inside the wizard's tenant list.
 */
export function PersonFields({
  bind,
  fieldError,
}: {
  bind: (field: keyof PersonDraft) => UseFormRegisterReturn;
  fieldError: (field: keyof PersonDraft) => string | undefined;
}) {
  return (
    <>
      <div className="grid gap-4 sm:grid-cols-2">
        <TextInput
          label="Jméno"
          autoComplete="given-name"
          hint={fieldError("firstName")}
          aria-invalid={fieldError("firstName") ? true : undefined}
          {...bind("firstName")}
        />
        <TextInput
          label="Příjmení"
          autoComplete="family-name"
          hint={fieldError("lastName")}
          aria-invalid={fieldError("lastName") ? true : undefined}
          {...bind("lastName")}
        />
        <TextInput
          label="E-mail (nepovinné)"
          type="email"
          autoComplete="email"
          hint={fieldError("email")}
          aria-invalid={fieldError("email") ? true : undefined}
          {...bind("email")}
        />
        <TextInput
          label="Telefon (nepovinné)"
          type="tel"
          autoComplete="tel"
          hint={fieldError("phone")}
          aria-invalid={fieldError("phone") ? true : undefined}
          {...bind("phone")}
        />
        <TextInput
          label="Datum narození (nepovinné)"
          type="date"
          hint={fieldError("dateOfBirth")}
          aria-invalid={fieldError("dateOfBirth") ? true : undefined}
          {...bind("dateOfBirth")}
        />
      </div>

      <fieldset className="flex flex-col gap-4 rounded-lg border border-slate-200 p-4">
        <legend className="px-1 text-sm font-semibold text-slate-900">Adresa (nepovinné)</legend>
        <div className="grid gap-4 sm:grid-cols-2">
          <TextInput
            label="Ulice"
            hint={fieldError("street")}
            aria-invalid={fieldError("street") ? true : undefined}
            {...bind("street")}
          />
          <TextInput
            label="Číslo popisné"
            hint={fieldError("houseNumber")}
            aria-invalid={fieldError("houseNumber") ? true : undefined}
            {...bind("houseNumber")}
          />
          <TextInput
            label="Doplňující adresa"
            className="sm:col-span-2"
            hint={fieldError("addressLine2")}
            aria-invalid={fieldError("addressLine2") ? true : undefined}
            {...bind("addressLine2")}
          />
          <TextInput
            label="Město"
            hint={fieldError("city")}
            aria-invalid={fieldError("city") ? true : undefined}
            {...bind("city")}
          />
          <TextInput
            label="PSČ"
            hint={fieldError("postalCode")}
            aria-invalid={fieldError("postalCode") ? true : undefined}
            {...bind("postalCode")}
          />
          <TextInput
            label="Kód země"
            maxLength={2}
            hint={fieldError("countryCode")}
            aria-invalid={fieldError("countryCode") ? true : undefined}
            {...bind("countryCode")}
          />
        </div>
      </fieldset>

      <TextareaInput
        label="Poznámka (nepovinné)"
        hint={fieldError("note")}
        {...bind("note")}
      />
    </>
  );
}
